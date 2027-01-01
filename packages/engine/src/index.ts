import type { Answer, Explorer, Failure } from './contract';
import { explorerOf } from './explorer';
import { CLOSED, NOT_STARTED, STOPPED } from './failures';
import type { Question, Reply, Start } from './protocol';

export type * from './contract';

/** The code of the worker, written here by build.js. */
declare const WORKER: string;

/**
 * Opens a file in a worker of its own: it never blocks the screen, and when the
 * module stops, the other files stay open. The bytes move to the worker, and
 * cannot be used here afterwards.
 *
 * `zone` is the time zone of the computer, such as `Europe/Paris`.
 */
export async function open(
  module: WebAssembly.Module,
  file: Uint8Array<ArrayBuffer>,
  zone: string
): Promise<Answer<Explorer>> {
  const { send, end } = startWorker();
  const opened = await send({ module, file, zone }, [file.buffer]);
  if (!opened.ok) {
    end(CLOSED);
    return opened;
  }
  return { ok: true, value: explorerOf(send, () => end(CLOSED)) };
}

function startWorker() {
  const url = URL.createObjectURL(new Blob([WORKER], { type: 'text/javascript' }));
  const worker = new Worker(url);
  URL.revokeObjectURL(url);

  const waiting: ((reply: Reply) => void)[] = [];
  let hasStarted = false;
  let ended: Reply | undefined;

  /** From now on, every answer is this failure. */
  function end(failure: Failure): void {
    worker.terminate();
    ended ??= { ok: false, failure };
    for (const resolve of waiting.splice(0)) resolve(ended);
  }

  worker.onerror = () => end(hasStarted ? STOPPED : NOT_STARTED);
  worker.onmessage = ({ data }: MessageEvent<Reply>) => {
    hasStarted = true;
    waiting.shift()?.(data);
    if (!data.ok && data.failure.kind === 'stopped') end(data.failure);
  };

  function send(message: Start | Question, moved: Transferable[] = []): Promise<Reply> {
    return new Promise((resolve) => {
      if (ended) return resolve(ended);
      waiting.push(resolve);
      worker.postMessage(message, moved);
    });
  }
  return { send, end };
}
