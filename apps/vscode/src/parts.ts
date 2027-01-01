import type { Answer, Failure } from '@rdata-viewer/engine';
import type { FileInfo } from '@rdata-viewer/ui';
import type { Bytes, Part } from './messages';

const SIZE = 2 ** 20;
/** How many leave before the first one has arrived: to another computer, each takes time. */
const AHEAD = 8;

const TOO_LARGE: Failure = {
  kind: 'tooLarge',
  message: 'opening this file takes too much memory',
};

/** Stops when nobody waits for this file any more. */
export async function sendParts(
  file: FileInfo,
  bytes: Uint8Array,
  send: (part: Part) => PromiseLike<unknown>,
  signal: AbortSignal
): Promise<void> {
  const sent: PromiseLike<unknown>[] = [];
  // An empty file has one part too.
  for (let at = 0; at === 0 || at < bytes.length; at += SIZE) {
    await sent.at(-AHEAD);
    if (signal.aborted) return;
    // With a view, a page receives all the memory behind.
    const part = new Uint8Array(bytes.subarray(at, at + SIZE));
    sent.push(send({ type: 'part', file, at, bytes: part }));
  }
}

/** Gives a function that receives the parts, and returns the file with the last one. */
export function partsReceiver(): (part: Part) => Answer<Bytes> | undefined {
  let whole: Bytes | undefined;
  return ({ file, at, bytes }) => {
    if (at === 0) {
      whole = undefined;
      try {
        whole = new Uint8Array(file.size);
      } catch {
        return { ok: false, failure: TOO_LARGE };
      }
    }
    // The end of a file that is too large, or of what was sent to the page before this one.
    if (!whole) return undefined;
    whole.set(bytes, at);
    return at + bytes.length === file.size ? { ok: true, value: whole } : undefined;
  };
}
