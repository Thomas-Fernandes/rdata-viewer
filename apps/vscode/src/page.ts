import { type Answer, type Explorer, NOT_STARTED, open } from '@rdata-viewer/engine';
import { type Version, Viewer } from '@rdata-viewer/ui';
import type { Message, Request } from './messages';

declare function acquireVsCodeApi(): { postMessage(request: Request): void };

const { postMessage: ask } = acquireVsCodeApi();
/** Nothing at first, and when it cannot run: the next reading asks for it again. */
let engine: Promise<WebAssembly.Module | undefined> | undefined;
let receive: (version: Version) => void;

const viewer = new Viewer(document.body, {
  read: () =>
    new Promise((resolve) => {
      receive = resolve;
      ask(engine ? 'read' : 'start');
    }),
  openWith: () => ask('openWith'),
});

addEventListener('message', ({ data }: MessageEvent<Message>) => {
  if (data.type === 'changed') viewer.refresh();
  else if (data.type === 'engine') {
    engine = WebAssembly.compile(data.wasm).catch(() => {
      engine = undefined;
      return engine;
    });
  } else receive({ file: data.file, opened: openFile(data) });
});

async function openFile(
  message: Extract<Message, { type: 'file' | 'failure' }>
): Promise<Answer<Explorer>> {
  if (message.type === 'failure') {
    return { ok: false, failure: { kind: 'stopped', message: message.message } };
  }
  const module = await engine;
  return module ? open(module, message.bytes) : { ok: false, failure: NOT_STARTED };
}

viewer.refresh();
