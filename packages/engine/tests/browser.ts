import { gzipSync } from 'node:zlib';
import { afterAll, beforeAll, expect, test } from 'vitest';
import { testEngine } from './engine';
import { fixtureWithText, longTable } from './files';
import { type BrowserName, POLICY, startBrowser, withMemory } from './hosts';
import { unwrap } from './text';

/** What the package does in every browser. */
export function testPackage(name: BrowserName): void {
  let browser: Awaited<ReturnType<typeof startBrowser>>;
  beforeAll(async () => {
    browser = await startBrowser(name);
  });
  afterAll(() => browser.close());

  testEngine((file, zone) => browser.open(file, zone));

  test('a million rows open quickly', async () => {
    const file = new Uint8Array(gzipSync(longTable(1_000_000), { level: 1 }));
    const start = performance.now();
    const explorer = unwrap(await browser.open(file));
    const rows = unwrap(await explorer.rows('', 999_999, 1_000_000, 0, 2));
    const time = performance.now() - start;
    expect(rows[0]?.cells.map(({ text }) => text)).toEqual(['1000000', '500000.0']);
    // About 0.3 s here. The computers of the CI are slower.
    expect(time).toBeLessThan(2000);
  });

  test('a module that stops takes only its file with it', async () => {
    const [valid] = fixtureWithText('data-frame.rds');
    const other = unwrap(await browser.open(valid));
    // Enough memory to open the file, and not for so many rows.
    const explorer = unwrap(await browser.open(longTable(10_000), 'UTC', withMemory(100)));
    const questions = [explorer.rows('', 0, 10_000, 0, 2), explorer.objects()];
    const stopped = { ok: false, failure: { kind: 'stopped' } };
    expect(await Promise.all(questions)).toMatchObject([stopped, stopped]);
    expect(await explorer.objects()).toMatchObject(stopped);

    expect(await other.table('')).toMatchObject({ ok: true });
    expect(await browser.open(valid)).toMatchObject({ ok: true });
  });

  test('a closed file gives its memory back', async () => {
    const { page, open, close } = await startBrowser(name);
    const workers = expect.poll(() => page.workers().length);
    await open(new Uint8Array(3));
    await workers.toBe(0);
    const explorer = unwrap(await open(fixtureWithText('data-frame.rds')[0]));
    await workers.toBe(1);
    explorer.close();
    expect(await explorer.objects()).toMatchObject({ failure: { kind: 'closed' } });
    await workers.toBe(0);
    await close();
  });

  test('a worker that cannot start is a failure too', async () => {
    const strict = await startBrowser(name, POLICY.slice(0, 3));
    const [file] = fixtureWithText('data-frame.rds');
    expect(await strict.open(file)).toMatchObject({ failure: { kind: 'notStarted' } });
    await strict.close();
  });
}
