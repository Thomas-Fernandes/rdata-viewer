import { gzipSync } from 'node:zlib';
import { expect, test, vi } from 'vitest';
import { initSync } from '../dist/bindings/wasm';
import { serve } from '../src/serve';
import { FILE, longTable, valid, wasm } from './files';

const module = new WebAssembly.Module(wasm);

test('the module is small', () => {
  expect(gzipSync(wasm).length).toBeLessThan(355_000);
});

test('a long table takes little more than its values', () => {
  const { memory } = initSync({ module });
  // Objects inside each other need the 4 MB of stack of .cargo/config.toml.
  expect(memory.buffer.byteLength).toBeGreaterThan(4 * 2 ** 20);

  const rows = 2_000_000;
  const answer = serve();
  answer({ module, file: longTable(rows), zone: 'UTC' });
  expect(answer({ name: 'rows', args: ['', rows - 3, rows, 0, 2, FILE] })).toMatchObject({
    ok: true,
  });
  expect(memory.buffer.byteLength).toBeLessThan(1.5 * 12 * rows);
});

test('a file that was read in full is forgotten', () => {
  const answer = serve();
  const file = longTable(20_000);
  answer({ module, file, zone: 'UTC' });
  expect(file.buffer.byteLength).toBe(0);
  const row = answer({ name: 'rows', args: ['', 19_999, 20_000, 0, 2, FILE] });
  expect(row).toMatchObject({ value: [{ cells: [{ text: '20000' }, { text: '10000.0' }] }] });
});

test('a file opens in a browser that cannot free it', () => {
  const file = longTable(20_000);
  Object.defineProperty(file.buffer, 'transfer', { value: undefined });
  expect(serve()({ module, file, zone: 'UTC' })).toMatchObject({ ok: true });
});

test('a text that is too long for JavaScript does not stop the module', () => {
  const answer = serve();
  answer({ module, file: valid('data-frame.rds'), zone: 'UTC' });
  // What a browser does above 500 million characters or so.
  vi.spyOn(JSON, 'parse').mockImplementationOnce(() => {
    throw new RangeError('Invalid string length');
  });
  const cell = { name: 'cell', args: ['', 0, 0, FILE] } as const;
  expect(answer({ ...cell, args: [...cell.args] })).toMatchObject({ failure: { kind: 'tooMuch' } });
  expect(answer({ ...cell, args: [...cell.args] })).toMatchObject({ ok: true });
});
