// What the module computes and keeps for each value, whatever the speed of the computer.
import { readFileSync } from 'node:fs';
import { gzipSync } from 'node:zlib';
import { expect, test, vi } from 'vitest';
import { type Bytes, environment, FILE, table } from './files';

const counted = readFileSync(`${import.meta.dirname}/../dist/bindings/counted.wasm`);
const module = new WebAssembly.Module(counted);

const ROWS = 200_000;
const numbers = Float64Array.from({ length: ROWS }, (_, i) => (i * 0.6180339887498949) % 1);
const texts = (different: number) =>
  Array.from({ length: ROWS }, (_, i) => `text ${i % different}`);

/** Opens a file, in a new module that counts its instructions. */
async function open(file: Bytes) {
  vi.resetModules();
  const { initSync } = await import('../dist/bindings/wasm');
  const { serve } = await import('../src/serve');
  const exports = initSync({ module });
  const { memory, instructions } = exports as typeof exports & {
    instructions: WebAssembly.Global<'i64'>;
  };
  const before = memory.buffer.byteLength;
  const answer = serve();
  const count = (request: Parameters<typeof answer>[0]) => {
    const start = instructions.value;
    expect(answer(request)).toMatchObject({ ok: true });
    return Number(instructions.value - start);
  };
  return {
    opening: count({ module, file, zone: 'UTC' }),
    /** Shows 50 rows of 10 columns. */
    show: (row: number, column: number) =>
      count({ name: 'columns', args: ['', column, column + 10] }) +
      count({ name: 'rows', args: ['', row, row + 50, column, column + 10, FILE] }),
    list: (first: number) => count({ name: 'children', args: ['', first, first + 1000] }),
    sort: (isDown = true) => {
      const view = { sort: { column: 0, isDown }, filters: [] };
      return count({ name: 'arrange', args: ['', view, ROWS - 1] });
    },
    filter: (from: string | null, sorted?: number) => {
      const test = from === null ? null : ({ kind: 'range', from, to: null } as const);
      const filters = [{ column: 0, test, keepsValues: true, keepsMissing: false }];
      const sort = sorted === undefined ? null : { column: sorted, isDown: false };
      return count({ name: 'arrange', args: ['', { sort, filters }, null] });
    },
    values: () => count({ name: 'values', args: ['', 0] }),
    bytes: () => memory.buffer.byteLength - before,
    /** Takes all the memory that the module could still ask for, but these bytes. */
    leave: (bytes: number) => memory.grow(65_536 - (memory.buffer.byteLength + bytes) / 65_536),
  };
}

// A new version of Rust moves the instructions by a few percent, and not the bytes.
// What made the engine slow added 80 % of instructions or more. What made it heavy
// added 23 % of bytes or more. The limits are in between.
test.each([
  { name: 'whole numbers', values: Int32Array.from(numbers.keys()), open: 60, show: 3, bytes: 6 },
  { name: 'numbers', values: numbers, open: 110, show: 90, bytes: 11 },
  { name: 'different texts', values: texts(ROWS), open: 1100, show: 3, bytes: 20 },
  { name: 'texts that come again', values: texts(100), open: 1100, show: 3, bytes: 16 },
])('$name: under $open instructions to open, $show to show, $bytes bytes', async (most) => {
  const { opening, show, bytes } = await open(table({ x: most.values }));
  expect.soft(opening / ROWS).toBeLessThan(most.open);
  expect.soft(show(0, 0) / ROWS).toBeLessThan(most.show);
  expect.soft(bytes() / ROWS).toBeLessThan(most.bytes);
});

test.each([
  { name: 'numbers', values: numbers, sorting: 1500, added: 24 },
  { name: 'different texts', values: texts(ROWS), sorting: 3000, added: 36 },
])('$name: under $sorting instructions to sort once, $added bytes', async (most) => {
  const { show, sort, bytes } = await open(table({ x: most.values }));
  show(0, 0);
  const shown = bytes();
  expect.soft(sort() / ROWS).toBeLessThan(most.sorting);
  expect.soft((bytes() - shown) / ROWS).toBeLessThan(most.added);
  expect.soft(sort() / ROWS).toBeLessThan(30);
});

test('numbers are filtered as they are typed', async () => {
  const { show, filter, values, bytes } = await open(table({ x: numbers }));
  show(0, 0);
  const shown = bytes();
  expect.soft(values() / ROWS).toBeLessThan(450);
  expect.soft(filter('0.25') / ROWS).toBeLessThan(450);
  expect.soft(filter('0.5') / ROWS).toBeLessThan(450);
  expect.soft((bytes() - shown) / ROWS).toBeLessThan(10);
});

/** Opens a vector of R, written as text, with its attributes. */
const openVector = (type: number, element: string, attributes: Record<string, string>) => {
  const named = Object.entries(attributes).map(([name, value]) => `1026\n1\n${text(name)}${value}`);
  const vector = `${type + 768}\n${ROWS}\n${element.repeat(ROWS)}${named.join('')}254\n`;
  return open(new TextEncoder().encode(`A\n2\n263682\n131840\n${vector}`));
};
const text = (x: string) => `262153\n${x.length}\n${x}\n`;

test('missing texts are found without reading the others', async () => {
  const { filter, values } = await open(table({ x: texts(ROWS) }));
  expect.soft(values() / ROWS).toBeLessThan(200);
  expect.soft(filter(null) / ROWS).toBeLessThan(200);
  const haven = await openVector(16, text('y'), { class: `16\n1\n${text('haven_labelled')}` });
  expect.soft(haven.values() / ROWS).toBeLessThan(500);
});

test('only the texts of the rows that stay are sorted', async () => {
  const { show, filter, bytes } = await open(table({ x: numbers, y: texts(ROWS) }));
  show(0, 0);
  const shown = bytes();
  filter('0.9999', 1);
  expect.soft((bytes() - shown) / ROWS).toBeLessThan(8);
});

test('the last two views are kept', async () => {
  const { sort, filter } = await open(table({ x: numbers }));
  sort(true);
  sort(false);
  expect.soft(sort(true) / ROWS).toBeLessThan(30);
  // Another one takes the place of the oldest question.
  filter('0.5');
  expect.soft(sort(true) / ROWS).toBeLessThan(30);
  expect.soft(sort(false) / ROWS).toBeGreaterThan(100);
});

test('the last views are forgotten when the memory is short', async () => {
  const file = table({ x: numbers });
  const free = await open(file.slice());
  free.show(0, 0);
  const shown = free.bytes();
  free.sort(true);
  const { show, sort, filter, leave } = await open(file);
  show(0, 0);
  leave(free.bytes() - shown);
  sort(true);
  // Each of them needs all the memory that is left.
  sort(false);
  filter('0.5');
  sort(true);
});

test('a long view is not kept beside another', async () => {
  // Numbers from 1, that R only describes.
  const described = '238 2 1 262153 14 compact_intseq 2 1 262153 4 base 2 13 1 13 254 14 3';
  const rows = 25_000_001;
  const content = `A 2 263682 131840 ${described} ${rows} 1 1 254 `.replaceAll(' ', '\n');
  const { filter } = await open(new TextEncoder().encode(content));
  filter('1');
  expect.soft(filter('2') / rows).toBeGreaterThan(10);
  expect.soft(filter('2') / rows).toBeLessThan(1);
  expect.soft(filter('1') / rows).toBeGreaterThan(10);
});

test('long texts are not compared again with each short one', async () => {
  const sizes = Array.from({ length: 2500 }, (_, i) => (i < 500 ? 16_000 : 8 * (i - 500)));
  const file = table({ x: sizes.map((size) => 'x'.repeat(size)) });
  const bytes = file.length;
  const { sort } = await open(file);
  expect(sort() / bytes).toBeLessThan(200);
});

const columns = (count: number, values: Float64Array) =>
  table(Object.fromEntries(Array.from({ length: count }, (_, i) => [`x${i}`, values])));

test('the file is not read again for other rows and columns', async () => {
  const { opening, show } = await open(
    new Uint8Array(gzipSync(columns(20, numbers.slice(0, 20_000))))
  );
  expect(show(0, 0) + show(10_000, 0) + show(0, 10)).toBeLessThan(opening / 2);
});

test('what is shown costs little more in a table of many columns', async () => {
  const few = await open(columns(20, numbers.slice(0, 50)));
  const many = await open(columns(1000, numbers.slice(0, 50)));
  expect(many.show(0, 10)).toBeLessThan(2 * few.show(0, 10));
});

test('the last lines of a large environment cost what the first ones do', async () => {
  const { list } = await open(environment(Array.from({ length: 20_000 }, (_, i) => `x${i}`)));
  // Sorts the variables, once.
  list(0);
  expect(list(19_000)).toBeLessThan(2 * list(0));
});
