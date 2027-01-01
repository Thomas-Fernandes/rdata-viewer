import { type Answer, type Explorer, NOT_STARTED, open } from '@rdata-viewer/engine';
import { type Version, Viewer } from '@rdata-viewer/ui';
import type { Bytes, Message, Request } from './messages';
import { partsReceiver } from './parts';

declare function acquireVsCodeApi(): { postMessage(request: Request): void };

const { postMessage: ask } = acquireVsCodeApi();
/** Nothing at first, and when it cannot run: the next reading asks for it again. */
let engine: Promise<WebAssembly.Module | undefined> | undefined;
let receive: (version: Version) => void;
const receivePart = partsReceiver();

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
  } else {
    const whole = data.type === 'part' ? receivePart(data) : unreadable(data.message);
    if (whole) receive({ file: data.file, opened: openFile(whole) });
  }
});

/** VS Code says why. */
function unreadable(message: string): Answer<Bytes> {
  return { ok: false, failure: { kind: 'stopped', message } };
}

async function openFile(bytes: Answer<Bytes>): Promise<Answer<Explorer>> {
  if (!bytes.ok) return bytes;
  const module = await engine;
  return module ? open(module, bytes.value) : { ok: false, failure: NOT_STARTED };
}

viewer.refresh();
