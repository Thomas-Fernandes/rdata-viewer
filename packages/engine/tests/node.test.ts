import { gzipSync } from 'node:zlib';
import { expect, test } from 'vitest';
import { initSync } from '../dist/bindings/wasm';
import { testEngine } from './engine';
import { longTable } from './files';
import { openInNode, wasm } from './hosts';
import { unwrap } from './text';

test('the module is small, and a long table takes little more than its values', async () => {
  expect(gzipSync(wasm).length).toBeLessThan(340_000);
  const { memory } = initSync({ module: wasm });
  // Objects inside each other need the 4 MB of stack of .cargo/config.toml.
  expect(memory.buffer.byteLength).toBeGreaterThan(4 * 2 ** 20);

  const rows = 2_000_000;
  const explorer = unwrap(await openInNode(longTable(rows)));
  unwrap(await explorer.rows('', rows - 3, rows, 0, 2));
  expect(memory.buffer.byteLength).toBeLessThan(1.5 * 12 * rows);
});

testEngine(openInNode);
