import { Explorer, initSync } from '../dist/bindings/wasm';
import type { Failure, Questions } from './contract';
import type { Question, Reply, Start } from './protocol';

/** Opens the file of the first message, and answers the next ones. */
export function serve(): (message: Start | Question) => Reply {
  let explorer: Questions;
  return (message) => {
    try {
      if ('name' in message) {
        return { ok: true, value: Reflect.apply(explorer[message.name], explorer, message.args) };
      }
      explorer = start(message);
      return { ok: true, value: undefined };
    } catch (error) {
      if (isFailure(error)) return { ok: false, failure: error };
      // The module has stopped. Uncaught, this ends the worker too.
      throw error;
    }
  };
}

function start({ module, file, zone }: Start): Questions {
  initSync({ module });
  const read = (position: number, buffer: Uint8Array) => {
    const part = file.subarray(position, position + buffer.length);
    buffer.set(part);
    return part.length;
  };
  // At once: an idle worker may never collect its garbage. Older browsers keep it.
  const close = () => void file.buffer.transfer?.(0);
  return new Explorer({ read, close }, zone);
}

/** What the module throws on purpose. */
function isFailure(error: unknown): error is Failure {
  return typeof error === 'object' && error !== null && 'kind' in error;
}
