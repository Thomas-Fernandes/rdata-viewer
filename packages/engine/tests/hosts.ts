import { readFile } from 'node:fs/promises';
import { chromium, firefox, type JSHandle } from 'playwright-core';
import type * as Engine from '../src';
import { explorerOf } from '../src/explorer';
import type { Question } from '../src/protocol';
import { type Bytes, wasm } from './files';

const browsers = { chromium, firefox };
export type BrowserName = keyof typeof browsers;

/** No more than what the package needs. */
export const POLICY = [
  "default-src 'none'",
  "script-src 'self' 'wasm-unsafe-eval'",
  'worker-src blob:',
];
const PAGES: Record<string, [type: string, body: string | Buffer]> = {
  '/': ['text/html', '<script type="module" src="/page.js"></script>'],
  '/page.js': ['text/javascript', `import { open } from '/index.js'; window.openFile = open;`],
  '/index.js': ['text/javascript', await readFile(`${import.meta.dirname}/../dist/index.js`)],
};
declare global {
  const openFile: typeof Engine.open;
}

/** The whole package, in a page where nothing else is allowed. */
export async function startBrowser(name: BrowserName, policy = POLICY) {
  const browser = await browsers[name].launch();
  const page = await browser.newPage({ timezoneId: 'Asia/Tokyo' });
  await page.route('**', (route) => {
    const [type, body] = PAGES[new URL(route.request().url()).pathname] ?? ['text/plain', ''];
    const headers = { 'content-type': type, 'content-security-policy': policy.join(';') };
    return route.fulfill({ headers, body });
  });
  await page.goto('http://engine.test');
  const module = await page.evaluateHandle((bytes) => WebAssembly.compile(bytes), wasm);

  async function open(file: Bytes, zone?: string): Promise<Engine.Answer<Engine.Explorer>> {
    const answer = await page.evaluateHandle(
      ([module, file, zone]) => openFile(module, file, zone),
      [module, file, zone] as const
    );
    const failure = await answer.evaluate((answer) => (answer.ok ? null : answer.failure));
    if (failure) return { ok: false, failure };
    const explorer = (await answer.getProperty('value')) as JSHandle<Engine.Explorer>;

    const send = ({ name, args }: Question) =>
      explorer.evaluate(
        (explorer, [name, args]) => Reflect.apply(explorer[name], undefined, args) as never,
        [name, args] as const
      );
    const close = () => void explorer.evaluate((explorer) => explorer.close());
    return { ok: true, value: explorerOf(send, close) };
  }
  return { open, page, module, close: () => browser.close() };
}
