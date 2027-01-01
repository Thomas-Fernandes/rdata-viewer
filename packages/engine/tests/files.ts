import { readFileSync } from 'node:fs';

const fixtures = `${import.meta.dirname}/../../../fixtures/`;

interface Case {
  file: string;
  expected: string;
}

const { files, hostile }: Record<'files' | 'hostile', Case[]> = JSON.parse(
  readFileSync(`${fixtures}manifest.json`, 'utf8')
);
export const hostileFiles = hostile.map(({ file }) => file);

export function fixture(path: string): Uint8Array<ArrayBuffer> {
  return new Uint8Array(readFileSync(fixtures + path));
}

/** A file written by R 4.6, and how R shows it. */
export function fixtureWithText(name: string): [file: Uint8Array<ArrayBuffer>, text: unknown] {
  const found = files.find(({ file }) => file === `files/r-4.6/${name}`);
  if (!found) throw new Error(`no fixture ${name}`);
  const text = readFileSync(fixtures + found.expected.replace('expected/', 'texts/'), 'utf8');
  return [fixture(found.file), JSON.parse(text)];
}

/** `saveRDS(data.frame(n = 1:rows, half = 1:rows / 2))`, without R. */
export function longTable(rows: number): Uint8Array<ArrayBuffer> {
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
