import type { Answer, Explorer, Failure } from './contract';
import { explorerOf } from './explorer';
import { CLOSED, NOT_STARTED, STOPPED } from './failures';
import type { Question, Reply, Start } from './protocol';

export type * from './contract';
export { NOT_STARTED };

/** The code of the worker, written here by build.js. */
declare const WORKER: string;

/**
 * Opens a file in a worker of its own: it never blocks the screen, and when the
 * module stops, the other files stay open. The bytes move to the worker, and
 * cannot be used here afterwards.
 *
 * R shows some times in the zone of the computer, such as `Europe/Paris`.
 */
export async function open(
  module: WebAssembly.Module,
  file: Uint8Array<ArrayBuffer>,
  zone = Intl.DateTimeFormat().resolvedOptions().timeZone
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
  let ended: Reply | undefined;

  /** From now on, every answer is this failure. */
  function end(failure: Failure): void {
    worker.terminate();
    ended ??= { ok: false, failure };
    for (const resolve of waiting.splice(0)) resolve(ended);
  }

  // Only an error of its code has a message.
  worker.onerror = (event) => end(event instanceof ErrorEvent ? STOPPED : NOT_STARTED);
  worker.onmessage = ({ data }: MessageEvent<Reply>) => waiting.shift()?.(data);

  function send(message: Start | Question, moved: Transferable[] = []): Promise<Reply> {
    return new Promise((resolve) => {
      if (ended) return resolve(ended);
      waiting.push(resolve);
      try {
        worker.postMessage(message, moved);
      } catch {
        // These bytes have already moved to another worker.
        end(CLOSED);
      }
    });
  }
  return { send, end };
}
