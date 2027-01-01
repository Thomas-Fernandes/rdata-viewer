import { Explorer, initSync } from '../dist/bindings/wasm';
import type { Questions } from './contract';
import { isFailure, STOPPED } from './failures';
import type { Question, Reply, Start } from './protocol';

/** Opens the file of the first message, and answers the next ones. */
export function serve(): (message: Start | Question) => Reply {
  let explorer: Questions;
  return (message) =>
    reply(() => {
      if ('name' in message) {
        return Reflect.apply(explorer[message.name], explorer, message.args);
      }
      explorer = start(message);
    });
}

function start({ module, file, zone }: Start): Questions {
  initSync({ module });
  const read = (position: number, buffer: Uint8Array) => {
    const part = file.subarray(position, position + buffer.length);
    buffer.set(part);
    return part.length;
  };
  return new Explorer({ read }, zone);
}

function reply(run: () => unknown): Reply {
  try {
    return { ok: true, value: run() };
  } catch (error) {
    return { ok: false, failure: isFailure(error) ? error : STOPPED };
  }
}
