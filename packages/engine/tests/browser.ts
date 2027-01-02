import { gzipSync } from 'node:zlib';
import { afterAll, beforeAll, expect, test } from 'vitest';
import type { Failure, Filter, Test } from '../src';
import { type Bytes, FILE, fixture, hostileFiles, longTable, unwrap, valid } from './files';
import { type BrowserName, POLICY, startBrowser } from './hosts';

/** The package in a browser. That the values are those of R is tested in crates/explorer. */
export function testPackage(name: BrowserName): void {
  let browser: Awaited<ReturnType<typeof startBrowser>>;
  beforeAll(async () => {
    browser = await startBrowser(name);
  });
  afterAll(() => browser.close());

  const openValid = async (file: Bytes) => unwrap(await browser.open(file));
  const value = (text: string) => ({ text, state: 'value' });

  test.each([
    'container-v2-ascii-none.RData',
    'container-v3-xdr-bzip2.rds',
    'container-v3-xdr-xz.RData',
    'container-v3-xdr-zstd.rds',
  ])('%s opens', async (name) => {
    const explorer = await openValid(valid(name));
    expect(unwrap(await explorer.cell('1', 0, 1, FILE))).toEqual(value('31'));
  });

  test('an element says all that the contract promises', async () => {
    const explorer = await openValid(valid('table.rds'));
    expect(unwrap(await explorer.objects())).toEqual([
      {
        path: '',
        name: value(''),
        role: 'object',
        class: ['table'],
        typeOf: 'integer',
        dim: [2, 2],
        length: 4,
        preview: value('0, 1, 1, 1'),
        isTable: true,
        isCode: false,
        children: 0,
      },
    ]);
    const table = { rows: 2, columns: 2, rowTitle: value('size'), columnTitle: value('ok') };
    expect(unwrap(await explorer.table(''))).toEqual(table);
  });

  test('a column says all that the contract promises', async () => {
    const labelled = await openValid(valid('haven-labelled.rds'));
    expect(unwrap(await labelled.columns('', 1, 2))).toEqual([
      {
        path: '1',
        name: value('sex'),
        class: ['haven_labelled', 'vctrs_vctr', 'double'],
        typeOf: 'double',
        label: value('Sex'),
        zone: null,
        unit: null,
        isNumber: true,
        isStored: false,
        canSort: true,
        canFilter: true,
      },
    ]);
    const times = await openValid(valid('posixct-paris.rds'));
    expect(unwrap(await times.columns('', 0, 1))).toMatchObject([{ zone: 'Europe/Paris' }]);
    const sorted = await openValid(valid('shown-sorted.rds'));
    expect(unwrap(await sorted.columns('', 8, 9))).toMatchObject([{ unit: 'mins' }]);
    const classes = await openValid(valid('shown-classes.rds'));
    expect(unwrap(await classes.columns('', 1, 2))).toMatchObject([{ isStored: true }]);
  });

  test('a window has the rows and the columns that were asked for', async () => {
    const explorer = await openValid(valid('data-frame.rds'));
    expect(unwrap(await explorer.rows('', 1, 3, 0, 2, FILE))).toEqual([
      { row: 1, name: value('2'), cells: [value('Bo'), { text: 'NA', state: 'missing' }] },
      { row: 2, name: value('3'), cells: [{ text: '<NA>', state: 'missing' }, value('58')] },
    ]);
    expect(unwrap(await explorer.cell('', 0, 2, FILE))).toEqual(value('1.62'));
    const nested = await openValid(valid('shown-nested-columns.rds'));
    expect(unwrap(await nested.children('', 1, 2))).toMatchObject([{ path: '2' }]);
  });

  test('a view has its own rows', async () => {
    const explorer = await openValid(valid('data-frame.rds'));
    const view = { sort: { column: 1, isDown: true }, filters: [] };
    expect(unwrap(await explorer.arrange('', view, 0))).toEqual({ rows: 3, position: 1 });
    expect(unwrap(await explorer.rows('', 0, 2, 1, 2, view))).toEqual([
      { row: 2, name: value('3'), cells: [value('58')] },
      { row: 0, name: value('1'), cells: [value('31')] },
    ]);
    expect(unwrap(await explorer.cell('', 0, 1, view))).toEqual(value('58'));
    const lists = await openValid(valid('data-frame-list-column.rds'));
    const list = { sort: { column: 1, isDown: false }, filters: [] };
    expect(await lists.arrange('', list, null)).toMatchObject({ failure: { kind: 'notSortable' } });
  });

  test('a filter keeps some rows, and says what is wrong with its bounds', async () => {
    const explorer = await openValid(valid('data-frame.rds'));
    const ages = {
      known: 2,
      missing: 1,
      bounds: { from: '31', to: '58' },
      list: null,
      isTooLarge: false,
    };
    expect(unwrap(await explorer.values('', 1, ''))).toEqual(ages);
    const filter = { column: 1, test: null, keepsValues: false, keepsMissing: true };
    const ask = (change: Partial<Filter>) =>
      explorer.arrange('', { sort: null, filters: [{ ...filter, ...change }] }, 1);
    expect(unwrap(await ask({}))).toEqual({ rows: 1, position: 0 });
    const range = (from: string | null, to: string | null) =>
      ask({ test: { kind: 'range', from, to }, keepsValues: true, keepsMissing: false });
    expect(unwrap(await range('31', '57.5'))).toEqual({ rows: 1, position: null });
    const message = 'not a number, such as 12.5';
    const wrong = { column: 1, from: null, to: message };
    const failure = { kind: 'wrongBounds', message, wrong };
    expect(await range(null, 'x')).toEqual({ ok: false, failure });
  });

  test('a list has the values of a column, and a filter keeps some of them', async () => {
    const explorer = await openValid(valid('data-frame.rds'));
    const list = { total: 1, values: [{ text: 'Ana', count: 1 }] };
    const names = { known: 2, missing: 1, bounds: null, list, isTooLarge: false };
    expect(unwrap(await explorer.values('', 0, 'AN'))).toEqual(names);
    const kept = async (test: Test) => {
      const filter = { column: 0, test, keepsValues: true, keepsMissing: false };
      const rows = await explorer.rows('', 0, 3, 0, 1, { sort: null, filters: [filter] });
      return unwrap(rows).map(({ row }) => row);
    };
    expect(await kept({ kind: 'contains', text: 'AN' })).toEqual([0]);
    expect(await kept({ kind: 'oneOf', values: ['Ana', 'Zoe'], isExcluded: false })).toEqual([0]);
    expect(await kept({ kind: 'oneOf', values: ['Ana', 'Zoe'], isExcluded: true })).toEqual([1]);
  });

  test('questions asked together get their own answers', async () => {
    const explorer = await openValid(valid('data-frame.rds'));
    const questions = [0, 1, 2].map((row) => explorer.cell('', row, 1, FILE));
    const cells = (await Promise.all(questions)).map(unwrap);
    expect(cells.map(({ text }) => text)).toEqual(['31', 'NA', '58']);
  });

  test('no character is lost on the way', async () => {
    const explorer = await openValid(valid('shown-strings.rds'));
    const rows = unwrap(await explorer.rows('', 0, 12, 0, 1, FILE));
    expect(rows.map(({ cells }) => cells[0]?.text)).toEqual([
      'tab\\tline\\nreturn\\r',
      'quotes " \' `',
      'back\\\\slash',
      '\\001\\033\\177',
      '\\u0080\\u009f',
      'zero\u200bwidth',
      '\\u2028\\u2029',
      '  spaces  ',
      '👨\u200d👩',
      'NA',
      '<NA>',
      '<NA>',
    ]);
  });

  test('times are in the time zone of the computer', async () => {
    const midnight = async (zone?: string) => {
      const explorer = unwrap(await browser.open(valid('posixct.rds'), zone));
      return unwrap(await explorer.cell('', 0, 0, FILE)).text;
    };
    expect(await midnight()).toBe('1970-01-01 09:00:00 JST');
    expect(await midnight('UTC')).toBe('1970-01-01 00:00:00 UTC');
  });

  test('code says where it comes from', async () => {
    const written = await openValid(valid('function-source.rds'));
    expect(unwrap(await written.code(''))).toEqual({
      text: expect.stringContaining('function'),
      origin: 'source',
    });
    const formula = await openValid(valid('formula.rds'));
    expect(unwrap(await formula.code(''))).toMatchObject({ origin: 'deparsed' });
  });

  test.each([
    ['hostile/not-r.rds', 'notR', 'this is not an R data file'],
    ['hostile/truncated-gzip.rds', 'incomplete', 'it ends after 4,216 bytes'],
    ['hostile/corrupted-bzip2.rds', 'damaged', 'bzip2: invalid data'],
    ['hostile/lzma.rds', 'unsupported', 'cannot read the old .lzma compression (byte 0)'],
  ])('%s is refused: %s', async (path, kind, message) => {
    const failure = { kind, message };
    expect(await browser.open(fixture(path))).toEqual({ ok: false, failure });
  });

  test('a question without an answer says why', async () => {
    const explorer = await openValid(valid('list-nested.rds'));
    const kinds = { '9/9': 'notFound', nowhere: 'notFound', '': 'notATable' };
    for (const [path, kind] of Object.entries(kinds)) {
      expect(await explorer.table(path)).toMatchObject({ ok: false, failure: { kind } });
    }
    expect(await explorer.code('')).toMatchObject({ failure: { kind: 'notCode' } });
    const table = await openValid(longTable(60_000));
    expect(await table.rows('', 0, 60_000, 0, 2, FILE)).toMatchObject({
      failure: { kind: 'tooMuch' },
    });
  });

  test('hostile files do not stop the module', async () => {
    const failures = new Map<string, Failure['kind']>();
    for (const path of hostileFiles) {
      for (const answer of await lookAt(fixture(path))) {
        if (!answer.ok) failures.set(path, answer.failure.kind);
      }
    }
    expect(failures.get('hostile/huge-symbols.rds')).toBe('tooLarge');
    expect([...failures].filter(([, kind]) => kind === 'stopped')).toEqual([]);
  });

  /** Asks for a part of everything. */
  async function lookAt(file: Bytes) {
    const opened = await browser.open(file);
    if (!opened.ok) return [opened];
    const explorer = opened.value;
    const answers = [];
    for (const { path, children } of unwrap(await explorer.objects())) {
      answers.push(
        await explorer.children(path, 0, Math.min(children, 20)),
        await explorer.rows(path, 0, 3, 0, 3, FILE),
        await explorer.code(path)
      );
    }
    explorer.close();
    return answers;
  }

  test('a million rows open quickly', async () => {
    const file = new Uint8Array(gzipSync(longTable(1_000_000), { level: 1 }));
    const start = performance.now();
    const explorer = await openValid(file);
    const rows = unwrap(await explorer.rows('', 999_999, 1_000_000, 0, 2, FILE));
    const time = performance.now() - start;
    expect(rows[0]?.cells.map(({ text }) => text)).toEqual(['1000000', '500000.0']);
    // About 0.3 s here. The computers of the CI are slower.
    expect(time).toBeLessThan(3000);
  });

  test('a module that stops takes only its file with it', async () => {
    const other = await openValid(valid('data-frame.rds'));
    const explorer = await openValid(valid('data-frame.rds'));
    // Nothing can ask this: it is an error that nobody foresaw.
    const questions = [explorer.code(null as never), explorer.objects()];
    const stopped = { ok: false, failure: { kind: 'stopped' } };
    expect(await Promise.all(questions)).toMatchObject([stopped, stopped]);
    expect(await explorer.objects()).toMatchObject(stopped);

    expect(await other.table('')).toMatchObject({ ok: true });
    expect(await browser.open(valid('data-frame.rds'))).toMatchObject({ ok: true });
  });

  test('no worker stays when its file is closed, or cannot be opened', async () => {
    const { page, open, module, close } = await startBrowser(name);
    const workers = expect.poll(() => page.workers().length);
    await open(new Uint8Array(3));
    await workers.toBe(0);

    const explorer = unwrap(await open(valid('data-frame.rds')));
    await workers.toBe(1);
    explorer.close();
    expect(await explorer.objects()).toMatchObject({ failure: { kind: 'closed' } });
    await workers.toBe(0);

    // The first time, the bytes move to the worker.
    const again = await page.evaluate(
      async ([module, file]) => {
        const first = await openFile(module, file);
        if (first.ok) first.value.close();
        return openFile(module, file);
      },
      [module, valid('data-frame.rds')] as const
    );
    expect(again).toMatchObject({ failure: { kind: 'closed' } });
    await workers.toBe(0);
    await close();
  });

  test('a worker that cannot start is a failure too', async () => {
    const strict = await startBrowser(name, POLICY.slice(0, 2));
    const answer = await strict.open(valid('data-frame.rds'));
    expect(answer).toMatchObject({ failure: { kind: 'notStarted' } });
    await strict.close();
  });
}
