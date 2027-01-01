import { readFile } from 'node:fs/promises';
import { chromium, firefox, type Page } from 'playwright-core';
import type * as Engine from '../src';
import { explorerOf } from '../src/explorer';
import type { Question, Reply } from '../src/protocol';
import { serve } from '../src/serve';

type Bytes = Uint8Array<ArrayBuffer>;
export type Open = (file: Bytes, zone?: string) => Promise<Engine.Answer<Engine.Explorer>>;

const dist = (name: string) => readFile(`${import.meta.dirname}/../dist/${name}`);
export const wasm = new Uint8Array(await dist('module.wasm'));

/** The same module, that can have only `pages` of 64 KB of memory. */
export function withMemory(pages: number): Bytes {
  const MEMORY = 5;
  let at = 8;
  while (wasm[at] !== MEMORY) {
    const [size, start] = number(at + 1);
    at = start + size;
  }
  const [size, start] = number(at + 1);
  const [least] = number(start + 2);
  // One memory, with a limit.
  const memory = [1, 1, ...leb(least), ...leb(pages)];
  const end = wasm.subarray(start + size);
  return new Uint8Array([...wasm.subarray(0, at + 1), memory.length, ...memory, ...end]);
}

/** A number of the module, and where the next thing starts. */
function number(at: number): [value: number, end: number] {
  const byte = wasm[at] ?? 0;
  if (byte < 128) return [byte, at + 1];
  const [rest, end] = number(at + 1);
  return [(byte % 128) + 128 * rest, end];
}

function leb(value: number): number[] {
  return value < 128 ? [value] : [(value % 128) + 128, ...leb(Math.floor(value / 128))];
}

/** The module in Node, without its worker. */
export const openInNode: Open = async (file, zone = 'UTC') => {
  const answer = serve();
  const opened = answer({ module: await WebAssembly.compile(wasm), file, zone });
  if (!opened.ok) return opened;
  const close = () => {}; // Node gives the memory back when the tests end.
  return { ok: true, value: explorerOf(async (question) => answer(question), close) };
};

/** No more than what the package needs. */
export const POLICY = [
  "default-src 'none'",
  "connect-src 'self'",
  "script-src 'self' 'wasm-unsafe-eval'",
  'worker-src blob:',
];
const ORIGIN = 'http://engine.test';
const PAGE = `import { open } from '/index.js'; window.openFile = open;`;
declare const openFile: typeof Engine.open;

const browsers = { chromium, firefox };
export type BrowserName = keyof typeof browsers;

/** The whole package, in a page where nothing else is allowed. */
export async function startBrowser(name: BrowserName, policy = POLICY) {
  const browser = await browsers[name].launch();
  const page: Page = await browser.newPage();
  const files = new Map<string, [type: string, body: Uint8Array]>([
    ['/', ['text/html', Buffer.from('<script type="module" src="/page.js"></script>')]],
    ['/page.js', ['text/javascript', Buffer.from(PAGE)]],
    ['/index.js', ['text/javascript', await dist('index.js')]],
  ]);
  await page.route('**', (route) => {
    const found = files.get(new URL(route.request().url()).pathname);
    if (!found) return route.fulfill({ status: 404 });
    const headers = { 'content-type': found[0], 'content-security-policy': policy.join(';') };
    return route.fulfill({ headers, body: Buffer.from(found[1]) });
  });
  await page.goto(ORIGIN);

  const open = async (file: Bytes, zone = 'UTC', module = wasm): ReturnType<Open> => {
    files.set('/file', ['application/octet-stream', file]);
    files.set('/module', ['application/wasm', module]);
    const answer = await page.evaluateHandle(async (zone) => {
      const load = async (url: string) => (await fetch(url)).arrayBuffer();
      const module = await WebAssembly.compile(await load('/module'));
      return openFile(module, new Uint8Array(await load('/file')), zone);
    }, zone);
    const failure = await answer.evaluate((answer) => (answer.ok ? undefined : answer.failure));
    if (failure) return { ok: false, failure };

    const send = ({ name, args }: Question) =>
      answer.evaluate(
        (answer, [name, args]) =>
          answer.ok
            ? (Reflect.apply(answer.value[name], undefined, args) as Promise<Reply>)
            : answer,
        [name, args] as const
      );
    const close = () => void answer.evaluate((answer) => answer.ok && answer.value.close());
    return { ok: true, value: explorerOf(send, close) };
  };
  return { open, page, close: () => browser.close() };
}
