import { readFileSync } from 'node:fs';
import type { Answer } from '../src';

export type Bytes = Uint8Array<ArrayBuffer>;

const fixtures = `${import.meta.dirname}/../../../fixtures/`;
const read = (path: string) => new Uint8Array(readFileSync(path));

export const wasm = read(`${import.meta.dirname}/../dist/bindings/wasm_bg.wasm`);
export const fixture = (path: string): Bytes => read(fixtures + path);
/** A file written by R 4.6. */
export const valid = (name: string): Bytes => fixture(`files/r-4.6/${name}`);

const { hostile }: { hostile: { file: string }[] } = JSON.parse(
  readFileSync(`${fixtures}manifest.json`, 'utf8')
);
/** They take seconds each, and the tests of the crates read them too. */
const SLOW = ['hostile/huge-pairlist.rds', 'hostile/huge-zeros.rds'];
export const hostileFiles = hostile.map(({ file }) => file).filter((file) => !SLOW.includes(file));

export function unwrap<T>(answer: Answer<T>): T {
  if (!answer.ok) throw new Error(answer.failure.message);
  return answer.value;
}

/** `saveRDS(data.frame(n = 1:rows, half = 1:rows / 2))`, without R. */
export function longTable(rows: number): Bytes {
  const text = (value: string) => [ints(0x40009, value.length), Buffer.from(value)];
  const texts = (...values: string[]) => [ints(16, values.length), ...values.flatMap(text)];
  const attribute = (name: string) => [ints(0x402, 1), ...text(name)];
  const numbers = Int32Array.from({ length: rows }, (_, i) => i + 1);
  const halves = Float64Array.from({ length: rows }, (_, i) => (i + 1) / 2);
  const content = Buffer.concat([
    Buffer.from('X\n'),
    ints(2, 0x40602, 0x20300),
    ints(0x313, 2),
    ints(13, rows),
    Buffer.from(numbers.buffer).swap32(),
    ints(14, rows),
    Buffer.from(halves.buffer).swap64(),
    ...attribute('names'),
    ...texts('n', 'half'),
    ...attribute('class'),
    ...texts('data.frame'),
    ...attribute('row.names'),
    ints(13, 2, -(2 ** 31), -rows),
    ints(254),
  ]);
  return new Uint8Array(content);
}

/** Integers as R writes them. */
function ints(...values: number[]): Buffer {
  return Buffer.from(Int32Array.from(values).buffer).swap32();
}
