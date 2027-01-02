import type { Answer, Explorer, Questions } from './contract';
import type { Question, Reply } from './protocol';

/** Turns the methods of an explorer into questions. */
export function explorerOf(
  send: (question: Question) => Promise<Reply>,
  close: () => void
): Explorer {
  const ask =
    <Name extends keyof Questions>(name: Name) =>
    (...args: Parameters<Questions[Name]>) =>
      send({ name, args }) as Promise<Answer<ReturnType<Questions[Name]>>>;
  return {
    objects: ask('objects'),
    children: ask('children'),
    table: ask('table'),
    columns: ask('columns'),
    arrange: ask('arrange'),
    rows: ask('rows'),
    cell: ask('cell'),
    values: ask('values'),
    code: ask('code'),
    close,
  };
}
