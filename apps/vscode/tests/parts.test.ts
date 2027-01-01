import { expect, test } from 'vitest';
import type { Part } from '../src/messages';
import { partsReceiver, sendParts } from '../src/parts';

const PART = 2 ** 20;
const bytesOf = (size: number) => Uint8Array.from({ length: size }, (_, i) => i % 251);

async function partsOf(bytes: Uint8Array): Promise<Part[]> {
  const parts: Part[] = [];
  const send = async (part: Part) => parts.push(part);
  const file = { name: 'a.rds', size: bytes.length };
  await sendParts(file, bytes, send, new AbortController().signal);
  return parts;
}

test.each([0, 1, PART, PART + 1, 12 * PART + 5])(
  'a file of %i bytes arrives whole',
  async (size) => {
    const bytes = bytesOf(size);
    const received = (await partsOf(bytes)).map(partsReceiver());
    const last = received.pop();
    expect(last?.ok && Buffer.compare(last.value, bytes)).toBe(0);
    // VS Code stops for the time of a part, not for that of the file.
    expect(received).toEqual(Array(Math.max(Math.ceil(size / PART) - 1, 0)).fill(undefined));
  }
);

test('a part holds plain bytes, and its own only', async () => {
  // VS Code gives a Buffer, which can be a view of something larger.
  const parts = await partsOf(Buffer.from(new ArrayBuffer(PART + 9), 8, PART + 1));
  // A page does not receive a Buffer as bytes, and receives all the memory behind a view.
  expect(parts.map(({ bytes }) => Buffer.isBuffer(bytes))).toEqual([false, false]);
  expect(parts.map(({ bytes }) => bytes.buffer.byteLength)).toEqual([PART, 1]);
});

test('a new page does not take the end of what was sent before it', async () => {
  const [first, ...others] = await partsOf(bytesOf(3 * PART));
  const receive = partsReceiver();
  for (const part of others) expect(receive(part)).toBeUndefined();
  const received = [first, ...others].map((part) => part && receive(part)?.ok);
  expect(received).toEqual([undefined, undefined, true]);
});

test('a file that the page has no room for says it, and the next one arrives', async () => {
  const parts = await partsOf(bytesOf(3 * PART));
  const receive = partsReceiver();
  const before = parts.map(receive).at(-1);
  // The worker takes it.
  if (before?.ok) structuredClone(before.value, { transfer: [before.value.buffer] });
  const huge = { name: 'huge.rds', size: Number.MAX_SAFE_INTEGER };
  const [answer, ...others] = parts.map((part) => receive({ ...part, file: huge }));
  expect(answer).toMatchObject({ ok: false, failure: { kind: 'tooLarge' } });
  // They were on their way.
  expect(others).toEqual([undefined, undefined]);
  expect(parts.map(receive).at(-1)).toMatchObject({ ok: true });
});
