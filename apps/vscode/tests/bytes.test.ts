import { expect, test } from 'vitest';
import { forPage } from '../src/bytes';

test('a page receives the bytes of a file, and only them', () => {
  const memory = new Uint8Array([1, 2, 3, 4]).buffer;
  // A large file is not copied for nothing.
  expect(forPage(Buffer.from(memory)).buffer).toBe(memory);

  const part = forPage(Buffer.from(memory, 1, 2));
  expect(part).toEqual(new Uint8Array([2, 3]));
  expect(part.buffer.byteLength).toBe(2);
});
