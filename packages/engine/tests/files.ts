import { readFileSync } from 'node:fs';
import type { Answer, View } from '../src';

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

/** The rows as they are in the file. */
export const FILE: View = { sort: null, filters: [] };

export function unwrap<T>(answer: Answer<T>): T {
  if (!answer.ok) throw new Error(answer.failure.message);
  return answer.value;
}

/** `saveRDS(data.frame(n = 1:rows, half = 1:rows / 2))`, without R. */
export const longTable = (rows: number): Bytes =>
  table({
    n: Int32Array.from({ length: rows }, (_, i) => i + 1),
    half: Float64Array.from({ length: rows }, (_, i) => (i + 1) / 2),
  });

const HEADER = [Buffer.from('X\n'), ints(2, 0x40602, 0x20300)];
/** In UTF-8, which R writes in another way when it is only ASCII. */
const text = (value: string) => {
  const bytes = Buffer.from(value);
  return [ints(bytes.length === value.length ? 0x40009 : 0x8009, bytes.length), bytes];
};
const attribute = (name: string) => [ints(0x402, 1), ...text(name)];

/** An environment whose variables are all `NULL`, without R. */
export function environment(variables: string[]): Bytes {
  const values = variables.flatMap((name) => [...attribute(name), ints(254)]);
  return new Uint8Array(
    Buffer.concat([...HEADER, ints(4, 0, 253), ...values, ints(254, 254, 254)])
  );
}

/** `saveRDS(data.frame(...), compress = FALSE)`, without R. */
export function table(columns: Record<string, Int32Array | Float64Array | string[]>): Bytes {
  const texts = (values: string[]) => [ints(16, values.length), ...values.flatMap(text)];
  const values = Object.values(columns);
  const content = Buffer.concat([
    ...HEADER,
    ints(0x313, values.length),
    ...values.flatMap((column) => {
      if (Array.isArray(column)) return texts(column);
      const bytes = Buffer.from(column.slice().buffer);
      return column instanceof Int32Array
        ? [ints(13, column.length), bytes.swap32()]
        : [ints(14, column.length), bytes.swap64()];
    }),
    ...attribute('names'),
    ...texts(Object.keys(columns)),
    ...attribute('class'),
    ...texts(['data.frame']),
    ...attribute('row.names'),
    ints(13, 2, -(2 ** 31), -(values[0]?.length ?? 0)),
    ints(254),
  ]);
  return new Uint8Array(content);
}

/** Integers as R writes them. */
function ints(...values: number[]): Buffer {
  return Buffer.from(Int32Array.from(values).buffer).swap32();
}
