import { expect, test } from 'vitest';
import type { Failure } from '../src';
import { fixture, fixtureWithText, hostileFiles, longTable } from './files';
import type { Open } from './hosts';
import { textOf, unwrap } from './text';

/** What is true wherever the engine runs. */
export function testEngine(open: Open): void {
  const openValid = async (file: Uint8Array<ArrayBuffer>) => unwrap(await open(file));

  test.each([
    'array.rds',
    'container-v2-ascii-none.RData',
    'container-v3-xdr-bzip2.rds',
    'container-v3-xdr-xz.RData',
    'container-v3-xdr-zstd.rds',
    'data-frame-column-types.rds',
    'data-frame-list-column.rds',
    'data-frame-zero-rows.rds',
    'environment-cycle.rds',
    'factor-ordered.rds',
    'formula.rds',
    'function-source.rds',
    'haven-labelled.rds',
    'integer64.rds',
    'list-nested.rds',
    'lm.rds',
    'matrix-dimnames.rds',
    'null.rds',
    'rdata-names.RData',
    's4-nested.rds',
    'shown-date-times.rds',
    'shown-numbers.rds',
    'strings-bytes.rds',
    'strings-utf8.rds',
  ])('%s is shown like R shows it', async (name) => {
    const [file, text] = fixtureWithText(name);
    expect(await textOf(await openValid(file), text)).toEqual(text);
  });

  test('an element says all that the contract promises', async () => {
    const explorer = await openValid(fixtureWithText('table.rds')[0]);
    expect(unwrap(await explorer.objects())).toEqual([
      {
        path: '',
        name: { text: '', state: 'value' },
        role: 'object',
        class: ['table'],
        typeOf: 'integer',
        dim: [2, 2],
        length: 4,
        preview: { text: '0, 1, 1, 1', state: 'value' },
        isTable: true,
        children: 0,
      },
    ]);
    expect(unwrap(await explorer.table(''))).toEqual({
      rows: 2,
      columns: 2,
      rowTitle: { text: 'size', state: 'value' },
      columnTitle: { text: 'ok', state: 'value' },
    });
  });

  test('a column says all that the contract promises', async () => {
    const labelled = await openValid(fixtureWithText('haven-labelled.rds')[0]);
    expect(unwrap(await labelled.columns('', 1, 2))).toEqual([
      {
        path: '1',
        name: { text: 'sex', state: 'value' },
        class: ['haven_labelled', 'vctrs_vctr', 'double'],
        typeOf: 'double',
        label: { text: 'Sex', state: 'value' },
        zone: null,
        isNumber: true,
        isStored: false,
      },
    ]);
    const times = await openValid(fixtureWithText('posixct-paris.rds')[0]);
    expect(unwrap(await times.columns('', 0, 1))).toMatchObject([{ zone: 'Europe/Paris' }]);
    const classes = await openValid(fixtureWithText('shown-classes.rds')[0]);
    expect(unwrap(await classes.columns('', 1, 2))).toMatchObject([{ isStored: true }]);
  });

  test('a window has the rows and the columns that were asked for', async () => {
    const explorer = await openValid(fixtureWithText('data-frame.rds')[0]);
    const value = (text: string) => ({ text, state: 'value' });
    expect(unwrap(await explorer.rows('', 1, 3, 0, 2))).toEqual([
      { name: value('2'), cells: [value('Bo'), { text: 'NA', state: 'missing' }] },
      { name: value('3'), cells: [{ text: '<NA>', state: 'missing' }, value('58')] },
    ]);
    expect(unwrap(await explorer.cell('', 0, 2))).toEqual(value('1.62'));
    expect(unwrap(await explorer.children('', 1, 2))).toMatchObject([{ path: '1' }]);
  });

  test('times are in the time zone of the computer', async () => {
    const [file] = fixtureWithText('posixct.rds');
    const explorer = unwrap(await open(file, 'Asia/Tokyo'));
    expect(unwrap(await explorer.cell('', 0, 0)).text).toBe('1970-01-01 09:00:00 JST');
  });

  test('code says where it comes from', async () => {
    const written = await openValid(fixtureWithText('function-source.rds')[0]);
    expect(unwrap(await written.code(''))).toMatchObject({ origin: 'source' });
    const formula = await openValid(fixtureWithText('formula.rds')[0]);
    expect(unwrap(await formula.code(''))).toMatchObject({ origin: 'deparsed' });
  });

  test.each([
    ['hostile/not-r.rds', 'notR', 'this is not an R data file'],
    ['hostile/truncated-gzip.rds', 'incomplete', 'it ends after 4039 bytes'],
    ['hostile/corrupted-bzip2.rds', 'damaged', 'the file'],
    ['hostile/lzma.rds', 'unsupported', 'the old .lzma compression'],
  ])('%s is refused: %s', async (path, kind, message) => {
    const failure = { kind, message: expect.stringContaining(message) };
    expect(await open(fixture(path))).toEqual({ ok: false, failure });
  });

  test('a question without an answer says why', async () => {
    const explorer = await openValid(fixtureWithText('list-nested.rds')[0]);
    const kinds = { '9/9': 'notFound', nowhere: 'notFound', '': 'notATable' };
    for (const [path, kind] of Object.entries(kinds)) {
      expect(await explorer.table(path)).toMatchObject({ ok: false, failure: { kind } });
    }
    expect(await explorer.code('')).toMatchObject({ failure: { kind: 'notCode' } });
    const table = await openValid(longTable(60_000));
    expect(await table.rows('', 0, 60_000, 0, 2)).toMatchObject({ failure: { kind: 'tooMuch' } });
  });

  test('hostile files do not stop the module', async () => {
    const failures = new Map<string, Failure['kind']>();
    for (const path of hostileFiles) {
      for (const answer of await lookAt(open, fixture(path))) {
        if (!answer.ok) failures.set(path, answer.failure.kind);
      }
    }
    expect(failures.get('hostile/huge-symbols.rds')).toBe('tooLarge');
    // The workers of some browsers have no room for so many calls.
    failures.delete('hostile/nested-1000000.rds');
    expect([...failures.values()]).not.toContain('stopped');
  });
}

/** Asks for a part of everything. */
async function lookAt(open: Open, file: Uint8Array<ArrayBuffer>) {
  const opened = await open(file);
  if (!opened.ok) return [opened];
  const explorer = opened.value;
  const answers = [];
  for (const { path, children } of unwrap(await explorer.objects())) {
    answers.push(
      await explorer.children(path, 0, Math.min(children, 20)),
      await explorer.rows(path, 0, 3, 0, 3),
      await explorer.code(path)
    );
  }
  explorer.close();
  return answers;
}
