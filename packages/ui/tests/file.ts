import type { Locator, Page } from 'playwright-core';
import { beforeAll, test } from 'vitest';
import { type Bytes, fixture, longTable, table, valid, wasm } from '../../engine/tests/files';
import type { BrowserName } from '../../engine/tests/hosts';
import { buildPage } from './browsers';
import type { FilePage } from './file.page';
import { cell, findProblems, status } from './look';

declare const page: FilePage;

function ascii(...lines: (string | number)[]): Bytes {
  return new TextEncoder().encode(`${lines.join('\n')}\n`);
}

/** An object, as the lines of a file. */
type Lines = (string | number)[];

const text = (value: string): Lines => [
  ...[262153, value.length],
  value.replaceAll('\\', '\\\\').replaceAll('\n', '\\n').replaceAll(' ', '\\040'),
];
const texts = (...values: string[]): Lines => [16, values.length, ...values.flatMap(text)];
const numbers = (length: number): Lines => [
  ...[13, length],
  ...Array.from({ length }, (_, i) => i + 1),
];
const attribute = (name: string, value: Lines): Lines => [1026, 1, ...text(name), ...value];

/** `list()`, with an attribute when there is a `note`. */
function list(values: Record<string, Lines>, note: Lines = []): Lines {
  const names = attribute('names', texts(...Object.keys(values)));
  const items = Object.values(values);
  return [531, items.length, ...items.flat(), ...names, ...note, 254];
}

/** `data.frame()`, where a column can be another one, and names can be repeated. */
function frame(rows: number, ...columns: [name: string | Lines, values: Lines][]): Lines {
  const names = columns.flatMap(([name]) => (typeof name === 'string' ? text(name) : name));
  return [
    ...[787, columns.length, ...columns.flatMap(([, values]) => values)],
    ...attribute('names', [16, columns.length, ...names]),
    ...attribute('class', texts('data.frame')),
    ...attribute('row.names', [13, 2, 'NA', -rows]),
    254,
  ];
}

/** Columns of numbers with these names. */
const named = (rows: number, ...names: string[]): Lines =>
  frame(rows, ...names.map((name): [string, Lines] => [name, numbers(rows)]));
const integers = (...values: (number | 'NA')[]): Lines => [13, values.length, ...values];
const series = (name: string, length: number) =>
  Array.from({ length }, (_, i) => `${name}${i + 1}`);

const rds = (object: Lines): Bytes => ascii('A', 2, 263682, 131840, ...object);
const rdata = (objects: Record<string, Lines>): Bytes =>
  ascii(
    ...['RDA2', 'A', 2, 263682, 131840],
    ...Object.entries(objects).flatMap(([name, object]) => attribute(name, object)),
    254
  );

/** A text of 1,500 characters: a cell shows 1,000. */
const LONG_TEXT = rds(texts(`${'x'.repeat(1499)}y`));

/** `matrix(list(1:400, 1:10001), 2, 1)` */
const LONG_CELLS = rds([
  ...[531, 2, ...numbers(400), ...numbers(10_001)],
  ...[...attribute('dim', [13, 2, 2, 1]), 254],
]);

/** `list("caf\xe9")`, by a program that does not say its encoding. */
const UNREADABLE = rds([19, 1, 16, 1, 9, 4, 'caf\\351']);

/** `save()` of lists of numbers, by name, without R. */
export const lists = (lengths: Record<string, number>): Bytes =>
  rdata(
    Object.fromEntries(
      Object.entries(lengths).map(([name, length]) => [
        name,
        [19, length, ...Array.from({ length }, (_, i) => [13, 1, i + 1]).flat()],
      ])
    )
  );

export const show = (tab: Page, name: string, file: Bytes) =>
  tab.evaluate(([wasm, name, file]) => page.show(wasm, name, file), [wasm, name, file] as const);
const line = (tab: Page, name: string) =>
  tab.getByRole('treeitem', { name: new RegExp(`^${name}( |$)`) });
const place = (tab: Page) => tab.locator('.path').innerText();

/** What the viewer does with the real engine, in every browser. */
export function testFile(name: BrowserName): void {
  let openPage: Awaited<ReturnType<typeof buildPage>>;
  beforeAll(async () => {
    openPage = await buildPage(name, 'file.page.ts');
  });

  async function open(fileName: string, file: Bytes): Promise<Page> {
    const tab = await openPage();
    await show(tab, fileName, file);
    return tab;
  }

  test.concurrent('a file with one table shows it, without a tree', async ({ expect }) => {
    const tab = await open('people.rds', valid('data-frame.rds'));
    await cell(tab, 'Ana').waitFor();
    expect(await tab.getByRole('tree').count()).toBe(0);
    expect(await place(tab)).toMatch(/^people\s*data\.frame$/);
    const sideOf = (text: string) =>
      cell(tab, text).evaluate((element) => getComputedStyle(element).textAlign);
    expect([await sideOf('Ana'), await sideOf('31')]).toEqual(['start', 'right']);
    expect(await status(tab)).toMatch(/^3 rows · \d columns\s*\d+ bytes$/);
    await tab.close();
  });

  test.concurrent('the tree shows the objects, and what they hold', async ({ expect }) => {
    const tab = await open('both.RData', valid('container-v3-xdr-gzip.RData'));
    expect(await tab.getByRole('treeitem').allInnerTexts()).toEqual([
      expect.stringMatching(/^numbers\s*6$/),
      expect.stringMatching(/^people\s*3 × 3$/),
    ]);
    await line(tab, 'people').click();
    await cell(tab, 'Zoë').waitFor();
    expect(await line(tab, 'people').getAttribute('aria-selected')).toBe('true');
    expect(await status(tab)).toMatch(/^3 rows · 3 columns/);

    await tab.keyboard.press('ArrowUp');
    await tab.keyboard.press('Enter');
    await cell(tab, '0.3000000').waitFor();
    expect(await status(tab)).toMatch(/^6 values/);
    await tab.close();
  });

  test.concurrent('the slices of an array can be told apart', async ({ expect }) => {
    const tab = await open('array.rds', valid('shown-array-names.rds'));
    const inTree = tab.locator('.tree-name').nth(1);
    const inList = tab.locator('.list-name').first();
    for (const name of [inTree, inList]) {
      expect(await name.getAttribute('title')).toBe(await name.innerText());
    }
    await tab.close();
  });

  test.concurrent('a list shows its elements, and opens them', async ({ expect }) => {
    const tab = await open('all.rds', valid('container-v3-xdr-gzip.rds'));
    const rows = tab.locator('.list tbody tr');
    expect(await rows.nth(1).innerText()).toMatch(
      /^people\s+data\.frame\s+3 × 3\s+name, age, level$/
    );
    expect(await status(tab)).toMatch(/^3 elements/);

    await tab.getByRole('button', { name: 'people' }).click();
    await cell(tab, 'Zoë').waitFor();
    expect(await place(tab)).toMatch(/^all\s*people\s*data\.frame$/);
    await tab.locator('.path').getByRole('button', { name: 'all' }).click();
    await rows.first().waitFor();

    await line(tab, 'all').focus();
    await tab.keyboard.press('ArrowLeft');
    await expect.poll(() => tab.getByRole('treeitem').count()).toBe(1);
    await tab.keyboard.press('ArrowRight');
    await expect.poll(() => tab.getByRole('treeitem').count()).toBe(4);
    await tab.keyboard.press('ArrowLeft');
    await tab.getByRole('button', { name: 'people' }).click();
    // The tree shows where it is.
    await expect.poll(() => tab.getByRole('treeitem').count()).toBe(4);
    await tab.close();
  });

  test.concurrent('code has the numbers of its lines, and says where it comes from', async ({
    expect,
  }) => {
    const tab = await open('f.rds', valid('function-source.rds'));
    expect(await tab.locator('.code').innerText()).toMatch(/^1[\s\S]*function/);
    expect(await status(tab)).not.toContain('written again');
    await show(tab, 'f.rds', valid('formula.rds'));
    await expect.poll(() => status(tab)).toContain('written again');
    await tab.close();
  });

  test.concurrent('all that the engine calls code is shown as code', async ({ expect }) => {
    const symbol = [1, ...text('abc')];
    const code = {
      closure: [1027, 253, 254, ...symbol],
      special: [7, 2, 'if'],
      builtin: [8, 3, 'sum'],
      language: [6, ...symbol, 254],
      expression: [20, 1, ...symbol],
      symbol,
    };
    const tab = await open('code.RData', rdata({ ...code, other: symbol }));
    for (const name of Object.keys(code)) {
      await line(tab, name).click();
      await expect.poll(() => place(tab)).toContain(name);
      await expect.poll(() => tab.locator('.code').innerText()).toMatch(/abc|if|sum/);
    }
    await tab.evaluate(() => page.refuse('code', 'tooMuch'));
    await line(tab, 'other').click();
    await tab.getByRole('heading', { name: 'This cannot be shown' }).waitFor();
    await tab.close();
  });

  test.concurrent('the selected cell has all its digits, and can be copied', async ({ expect }) => {
    const tab = await open('both.RData', valid('container-v3-xdr-gzip.RData'));
    await cell(tab, '0.3333333').click();
    await expect.poll(() => status(tab)).toContain('numbers[3] 0.333333333333333');
    await tab.keyboard.press('Control+c');
    await expect.poll(() => clipboard(tab)).toMatch(/^0\.3{15,}$/);

    await line(tab, 'people').click();
    await cell(tab, '58').click();
    await expect.poll(() => status(tab)).toContain('age[3] 58');
    await tab.close();
  });

  /** What a user gets by pasting. The browser writes it a little after the key. */
  async function clipboard(tab: Page): Promise<string> {
    await tab.evaluate(() => {
      const area = document.createElement('textarea');
      document.querySelector('textarea')?.remove();
      document.body.append(area);
      area.focus();
    });
    await tab.keyboard.press('Control+v');
    return tab.locator('textarea').inputValue();
  }

  test.concurrent('what is not an ordinary value looks different', async ({ expect }) => {
    const styleOf = (at: Locator) =>
      at.evaluate((cell) => {
        const { color, fontStyle, textDecorationLine } = getComputedStyle(cell);
        return [color, fontStyle, textDecorationLine].join();
      });
    const texts = await open('texts.rds', valid('character.rds'));
    await cell(texts, '<NA>').waitFor();
    const styles = [await styleOf(cell(texts, 'NA')), await styleOf(cell(texts, '<NA>'))];
    expect(await texts.locator('.notice').count()).toBe(0);
    await texts.close();

    const bytes = await open('bytes.rds', valid('strings-bytes.rds'));
    const unreadable = cell(bytes, 'a\\\\xffb\\\\xe9');
    await unreadable.click();
    styles.push(await styleOf(unreadable));
    expect(await bytes.locator('.notice').innerText()).toContain('Some text cannot be read yet');
    await expect.poll(() => status(bytes)).toContain('its encoding is not known');
    await bytes.close();

    const classes = await open('classes.rds', valid('shown-classes.rds'));
    const stored = cell(classes, '2022-01-08').first();
    await stored.click();
    styles.push(await styleOf(stored));
    await expect.poll(() => status(classes)).toContain('R may print it in another way');
    await classes.close();
    expect(new Set(styles).size).toBe(4);

    const list = await open('list.rds', UNREADABLE);
    expect(await styleOf(list.locator('.list .is-unreadable'))).toBe(styles[2]);
    await list.close();
  });

  test.concurrent('a text is shown as R prints it, and copied as it is', async ({ expect }) => {
    const tab = await open('texts.rds', rds(texts('a\nb', 'x   y', 'a\\nb')));
    for (const [shown, copied] of [
      ['a\\nb', 'a\nb'],
      ['x   y', 'x   y'],
      ['a\\\\nb', 'a\\nb'],
    ] as const) {
      await tab.locator('.grid-cell').getByText(shown, { exact: true }).click();
      await expect.poll(() => tab.locator('.status-main').innerText()).toMatch(/^texts\[\d\] /);
      await expect
        .poll(async () => (await tab.locator('.status-main').innerText()).slice(9))
        .toBe(shown);
      await tab.keyboard.press('Control+c');
      await expect.poll(() => clipboard(tab)).toBe(copied);
    }
    const levels = attribute('levels', texts('p\nq'));
    const factor = [781, 1, 1, ...levels, ...attribute('class', texts('factor')), 254];
    await show(tab, 'texts.rds', rds(factor));
    await cell(tab, 'p\\nq').click();
    await expect.poll(() => status(tab)).toContain('texts[1] p\\nq');
    await tab.close();
  });

  test.concurrent('a name or a preview keeps its spaces', async ({ expect }) => {
    const tab = await open('spaces.rds', rds(list({ 'x   y': texts('a   b') })));
    expect(await tab.locator('.tree-name').last().innerText()).toBe('x   y');
    expect(await tab.locator('.list-name').innerText()).toBe('x   y');
    expect(await tab.locator('.list td').last().innerText()).toBe('"a   b"');
    await tab.locator('.list-name').click();
    await expect.poll(() => tab.locator('.path button').last().innerText()).toBe('x   y');
    await tab.close();
  });

  test.concurrent('what is inside is counted as R does', async ({ expect }) => {
    const note = attribute('note', texts('by hand'));
    const files: [file: Bytes, count: string][] = [
      [rds(list({ a: numbers(3) }, note)), '1 element · 1 attribute'],
      [rds(list({}, note)), '0 elements · 1 attribute'],
      [valid('array.rds'), '12 values · 2 slices'],
      [valid('s4-nested.rds'), '4 slots'],
      [rds(list({ long: numbers(1) })), '1 element'],
      // `nrow()` and `ncol()`, even when a column holds others.
      [valid('shown-nested-columns.rds'), '2 rows · 10 columns'],
      [valid('array-1d.rds'), '2 values'],
    ];
    const tab = await openPage();
    for (const [file, count] of files) {
      await show(tab, 'file.rds', file);
      await expect.poll(() => tab.locator('.status-count').innerText()).toBe(count);
    }
    await show(tab, 'file.rds', lists({ long: 1_200 }));
    await expect.poll(() => tab.locator('.status-count').innerText()).toBe('1,200 elements');
    await tab.close();
  });

  test.concurrent('a cell that cannot be read says why', async ({ expect }) => {
    const tab = await open('people.rds', valid('data-frame.rds'));
    await cell(tab, 'Ana').click();
    await expect.poll(() => status(tab)).toContain('name[1] Ana');
    await tab.evaluate(() => {
      navigator.clipboard.writeText = () => Promise.reject(new Error());
    });
    await tab.keyboard.press('Control+c');
    await expect.poll(() => status(tab)).toContain('It cannot be copied.');
    await cell(tab, '31').click();
    await expect.poll(() => status(tab)).toContain('age[1] 31');
    expect(await status(tab)).not.toContain('It cannot be copied.');
    await tab.evaluate(() => page.refuse('cell', 'tooMuch'));
    await cell(tab, 'Bo').click();
    await expect.poll(() => status(tab)).toContain('This cannot be shown. No room.');
    expect(await status(tab)).not.toContain('31');
    await tab.close();
  });

  test.concurrent('a list is copied whole, or says that it is too long', async ({ expect }) => {
    const tab = await open('cells.rds', LONG_CELLS);
    const cells = tab.locator('.grid-cell.is-cut');
    await cells.first().click();
    await expect.poll(() => status(tab)).toMatch(/cells\[1, 1\] 1, 2, 3, /);
    expect(await tab.locator('.status .is-cut').count()).toBe(1);
    expect(await status(tab)).not.toContain('only its start');
    await tab.keyboard.press('Control+c');
    await expect.poll(() => clipboard(tab)).toMatch(/^1, 2, 3, .*, 399, 400$/);
    await cells.last().click();
    await expect.poll(() => status(tab)).toContain('only its start');
    await tab.keyboard.press('Control+c');
    await expect.poll(() => clipboard(tab)).toBe('integer,10001…');
    await tab.close();
  });

  test.concurrent('a cell is copied, even after a text was selected', async ({ expect }) => {
    const tab = await open('people.rds', valid('data-frame.rds'));
    await tab.locator('.path .tag').dblclick();
    expect(await tab.evaluate(() => getSelection()?.toString())).toBe('frame');
    await cell(tab, 'Ana').click();
    await expect.poll(() => status(tab)).toContain('name[1] Ana');
    await tab.keyboard.press('Control+c');
    await expect.poll(() => clipboard(tab)).toBe('Ana');
    await tab.close();
  });

  test.concurrent('the place of a cell is the one that R wants', async ({ expect }) => {
    const tab = await open('counts.rds', valid('array-1d.rds'));
    await expect.poll(() => tab.locator('.grid-cell').count()).toBe(2);
    expect(await tab.locator('.title-name').innerText()).toBe('counts');
    await tab.locator('.grid-cell').last().click();
    await expect.poll(() => status(tab)).toContain('counts[2] ');

    await show(tab, 'cube.rds', valid('array.rds'));
    await tab.getByRole('button', { name: ', , v' }).click();
    await expect.poll(() => tab.locator('.grid-cell').count()).toBe(6);
    await tab.locator('.grid-cell').last().click();
    await expect.poll(() => status(tab)).toContain('cube[2, 3, 2] ');

    await show(tab, 'arrays.rds', valid('shown-array-names.rds'));
    await tab.getByRole('button', { name: '[[1]]' }).click();
    await expect.poll(() => tab.locator('.list-name').count()).toBe(4);
    await tab.locator('.list-name').nth(2).click();
    await expect.poll(() => tab.locator('.grid-cell').count()).toBe(4);
    await tab.locator('.grid-cell').last().click();
    await expect.poll(() => status(tab)).toContain('[[1]][2, 2, 1, 2] ');
    await tab.close();
  });

  test.concurrent('a long text is cut, and copied whole', async ({ expect }) => {
    const tab = await open('long.rds', LONG_TEXT);
    const cut = tab.locator('.grid-cell.is-cut');
    await cut.click();
    expect(await cut.evaluate((cell) => getComputedStyle(cell, '::after').content)).toBe('"…"');
    await expect.poll(() => status(tab)).toContain('long[1]');
    const end = tab.locator('.status .is-cut');
    expect(await end.evaluate((text) => getComputedStyle(text, '::after').content)).toBe('"…"');
    expect(await status(tab)).not.toContain('only its start');
    await tab.keyboard.press('Control+c');
    await expect.poll(() => clipboard(tab)).toMatch(/^x{1499}y$/);
    await tab.close();
  });

  test.concurrent('screen readers get the table, its size and the active cell', async ({
    expect,
  }) => {
    const tab = await open('both.RData', valid('container-v3-xdr-gzip.RData'));
    await line(tab, 'people').click();
    await cell(tab, '58').click();
    const grid = tab.getByRole('grid', { name: 'people' });
    expect(await grid.ariaSnapshot()).toBe(`- grid "people":
  - row "name chr age int level fct":
    - columnheader
    - columnheader "name chr":
      - text: name chr
      - button "Menu"
    - columnheader "age int":
      - text: age int
      - button "Menu"
    - columnheader "level fct":
      - text: level fct
      - button "Menu"
  - rowgroup:
    - row "1 Ana 31 a":
      - rowheader "1"
      - gridcell "Ana"
      - gridcell "31"
      - gridcell "a"
    - row "2 Zoë NA b":
      - rowheader "2"
      - gridcell "Zoë"
      - gridcell "NA"
      - gridcell "b"
    - row "3 <NA> 58 a":
      - rowheader "3"
      - gridcell "<NA>"
      - gridcell "58" [selected]
      - gridcell "a"`);
    // With their headers.
    expect(await grid.getAttribute('aria-rowcount')).toBe('4');
    expect(await grid.getAttribute('aria-colcount')).toBe('4');
    const active = await grid.getAttribute('aria-activedescendant');
    expect(await cell(tab, '58').getAttribute('id')).toBe(active);
    await tab.close();
  });

  /** The cells of each row on the screen, after its name. */
  /** In one go, as they can change between two questions. */
  const rows = (tab: Page) =>
    tab.evaluate(() =>
      [...document.querySelectorAll('.grid-body .grid-row')].map((row) =>
        [...row.children].map((cell) => cell.textContent).join(' ')
      )
    );
  const header = (tab: Page, name: string) =>
    tab.getByRole('columnheader', { name: new RegExp(`^${name} `) });
  const selected = (tab: Page) => tab.locator('.grid-cell[aria-selected=true]').innerText();
  const AGES: [id: [string, Lines], age: [string, Lines]] = [
    ['id', integers(11, 12, 13, 14)],
    ['age', integers(30, 'NA', 10, 30)],
  ];

  test.concurrent('a header sorts the rows as R does', async ({ expect }) => {
    const tab = await open('ages.rds', rds(frame(4, ...AGES)));
    await cell(tab, '13').click();
    await expect.poll(() => status(tab)).toContain('id[3] 13');
    const file = ['1 11 30', '2 12 NA', '3 13 10', '4 14 30'];
    for (const [order, expected, news] of [
      ['ascending', ['3 13 10', '1 11 30', '4 14 30', '2 12 NA'], 'Sorted by age, ascending'],
      ['descending', ['1 11 30', '4 14 30', '3 13 10', '2 12 NA'], 'Sorted by age, descending'],
      [null, file, 'In the order of the file'],
    ] as const) {
      await header(tab, 'age').click();
      await expect.poll(() => rows(tab)).toEqual(expected);
      expect(await header(tab, 'age').getAttribute('aria-sort')).toBe(order);
      await expect.poll(() => tab.locator('.unseen').innerText()).toBe(news);
      // The cell keeps its row, and the name that R gives it.
      expect(await selected(tab)).toBe('13');
      expect(await status(tab)).toContain('id[3] 13');
    }
    await tab.close();
  });

  test.concurrent('the last order that was asked for wins', async ({ expect }) => {
    const tab = await open('ages.rds', rds(frame(4, ...AGES)));
    await header(tab, 'id').waitFor();
    const orders = await tab.evaluateHandle(() => {
      const orders = new Set<string | null | undefined>();
      new MutationObserver(() => {
        orders.add(document.querySelector('[aria-sort]')?.textContent);
      }).observe(document.body, { subtree: true, childList: true, attributes: true });
      const [id, age] = document.querySelectorAll<HTMLElement>('.grid-head');
      age?.click();
      id?.click();
      id?.click();
      return orders;
    });
    await expect.poll(() => rows(tab)).toEqual(['4 14 30', '3 13 10', '2 12 NA', '1 11 30']);
    // The other ones were not even shown.
    expect(await orders.evaluate((orders) => [...orders])).toEqual([undefined, 'idint']);
    expect(await tab.locator('.unseen').innerText()).toBe('Sorted by id, descending');
    // At the start, then for the first order and for the last one.
    expect(await tab.evaluate(() => page.arranged)).toBe(3);
    await tab.close();
  });

  test.concurrent('the old rows stay until the new order is found', async ({ expect }) => {
    const tab = await open('ages.rds', rds(frame(4, ...AGES)));
    await header(tab, 'age').click();
    await expect.poll(async () => (await rows(tab))[0]).toBe('3 13 10');
    const before = await rows(tab);
    await tab.evaluate(() => page.hold('arrange'));
    await header(tab, 'id').click();
    await tab.getByRole('progressbar', { name: 'Finding the rows' }).waitFor();
    expect(await rows(tab)).toEqual(before);
    expect(await header(tab, 'age').getAttribute('aria-sort')).toBe('ascending');
    await cell(tab, '12').click();
    await expect.poll(() => status(tab)).toContain('id[2] 12');
    await tab.evaluate(() => page.accept());
    await expect.poll(async () => (await rows(tab))[0]).toBe('1 11 30');
    expect(await selected(tab)).toBe('12');
    expect(await status(tab)).toContain('id[2] 12');
    await tab.close();
  });

  test.concurrent('without its rows, a table can still be sorted', async ({ expect }) => {
    const tab = await open('ages.rds', rds(frame(4, ...AGES)));
    await header(tab, 'age').waitFor();
    await tab.evaluate(() => page.refuse('rows', 'tooMuch'));
    await header(tab, 'age').click();
    const notice = tab.locator('.notice');
    await expect.poll(() => notice.innerText()).toBe('These cells cannot be shown. No room.');
    await tab.locator('[aria-sort=ascending]').waitFor();
    await tab.evaluate(() => page.accept());
    await header(tab, 'id').click();
    await expect.poll(async () => (await rows(tab))[0]).toBe('1 11 30');
    expect(await notice.count()).toBe(0);
    await tab.close();
  });

  test.concurrent('an order that cannot be found says why', async ({ expect }) => {
    const tab = await open('ages.rds', rds(frame(4, ...AGES)));
    await header(tab, 'age').waitFor();
    const before = await rows(tab);
    await tab.evaluate(() => page.refuse('arrange', 'tooMuch'));
    await header(tab, 'age').click();
    const notice = tab.locator('.notice');
    await expect.poll(() => notice.innerText()).toBe('The rows have not changed. No room.');
    expect(await rows(tab)).toEqual(before);
    await tab.evaluate(() => page.accept());
    await header(tab, 'age').click();
    await expect.poll(async () => (await rows(tab))[0]).toBe('3 13 10');
    expect(await notice.count()).toBe(0);

    await tab.evaluate(() => {
      const [id, age] = document.querySelectorAll<HTMLElement>('.grid-head');
      page.refuse('arrange', 'tooMuch');
      age?.click();
      page.accept();
      id?.click();
    });
    await expect.poll(async () => (await rows(tab))[0]).toBe('1 11 30');
    expect(await header(tab, 'id').getAttribute('aria-sort')).toBe('ascending');
    expect(await notice.count()).toBe(0);
    await tab.close();
  });

  /** The open menu: its name, its texts, and what has the keys. */
  const menu = (tab: Page) =>
    tab.evaluate(() => {
      const dialog = document.querySelector('dialog[open]');
      const focus = document.activeElement;
      return [
        dialog?.textContent ?? '',
        focus?.getAttribute('role') ?? (focus?.closest('label') ?? focus)?.textContent,
      ];
    });

  test.concurrent('the menu of a column keeps the keys, then gives them back', async ({
    expect,
  }) => {
    const tab = await open('ages.rds', rds(frame(4, ...AGES)));
    await cell(tab, '10').click();
    const keys = tab.keyboard;
    await keys.press('Alt+ArrowDown');
    const text = 'age integerAscendingDescendingFromToValues3Missing1';
    await expect.poll(() => menu(tab)).toEqual([text, 'Ascending']);
    await tab.getByRole('dialog', { name: 'age', exact: true }).waitFor();
    for (const [key, focus] of [
      ['Shift+Tab', 'Missing1'],
      ['Tab', 'Ascending'],
      ['Tab', 'Descending'],
      ['Tab', 'From'],
      ['Shift+Tab', 'Descending'],
      ['ArrowDown', 'Descending'],
    ] as const) {
      await keys.press(key);
      expect(await menu(tab)).toEqual([text, focus]);
    }
    const pressed = () => tab.locator('dialog [aria-pressed=true]').allInnerTexts();
    await keys.press('Enter');
    await tab.locator('[aria-sort=descending]').waitFor();
    expect((await rows(tab))[1]).toBe('4 14 30');
    expect(await pressed()).toEqual(['Descending']);
    await keys.press('Enter');
    await expect.poll(async () => (await rows(tab))[1]).toBe('2 12 NA');
    expect(await pressed()).toEqual([]);
    // The engine is busy: the menu shows what was asked for last.
    await tab.evaluate(() => page.hold('arrange'));
    for (const key of ['Enter', 'Shift+Tab', 'Enter']) await keys.press(key);
    expect(await pressed()).toEqual(['Ascending']);
    await tab.evaluate(() => page.accept());
    await tab.locator('[aria-sort=ascending]').waitFor();
    await keys.press('Enter');
    await expect.poll(() => tab.locator('[aria-sort]').count()).toBe(0);

    await keys.press('Escape');
    await expect.poll(() => menu(tab)).toEqual(['', 'grid']);
    await keys.press('ArrowLeft');
    await expect.poll(() => status(tab)).toContain('id[3] 13');
    // From a header too.
    for (const key of ['Control+ArrowUp', 'ArrowUp', 'Alt+ArrowDown']) await keys.press(key);
    await expect.poll(async () => (await menu(tab))[1]).toBe('Ascending');
    await keys.press('Escape');
    await keys.press('ArrowDown');
    await expect.poll(() => status(tab)).toContain('id[1] 11');
    await tab.close();
  });

  const openMenu = async (tab: Page, name: string) => {
    await header(tab, name).locator('.title-menu').click();
    await tab.getByRole('checkbox', { name: 'Missing' }).waitFor();
  };
  /** Each letter is typed, as some events only come from the keys. */
  const type = async (tab: Page, field: string, text: string) => {
    await tab.getByLabel(field, { exact: true }).selectText();
    await tab.keyboard.press('Delete');
    await tab.keyboard.type(text);
    await tab.keyboard.press('Enter');
  };
  const GONE = 'Some filters are gone: they no longer fit this file.';
  const chips = (tab: Page) => tab.locator('.chip').allTextContents();

  test.concurrent('bounds and ticks choose the rows', async ({ expect }) => {
    const tab = await open('ages.rds', rds(frame(4, ...AGES)));
    await header(tab, 'age').waitFor();
    await openMenu(tab, 'age');
    const bounds = ['From', 'To'].map((name) => tab.getByLabel(name, { exact: true }));
    const most = bounds.map((field) => field.getAttribute('placeholder'));
    expect(await Promise.all(most)).toEqual(['10', '30']);
    const missing = tab.getByRole('checkbox', { name: 'Missing' });
    const values = tab.getByRole('checkbox', { name: 'Values' });

    await type(tab, 'From', ' 20 ');
    await expect.poll(() => rows(tab)).toEqual(['1 11 30', '4 14 30']);
    expect(await chips(tab)).toEqual(['age ≥ 20']);
    expect(await status(tab)).toMatch(/^2 of 4 rows · 2 columns/);
    expect(await tab.locator('dialog [role=status]').innerText()).toBe('2 of 4 rows');
    // As `subset()` does.
    expect(await missing.isChecked()).toBe(false);
    await missing.click();
    await expect.poll(() => rows(tab)).toEqual(['1 11 30', '2 12 NA', '4 14 30']);
    expect(await chips(tab)).toEqual(['age ≥ 20, or missing']);
    await type(tab, 'To', '25');
    await expect.poll(() => chips(tab)).toEqual(['age 20 to 25, or missing']);
    await expect.poll(() => rows(tab)).toEqual(['2 12 NA']);
    await type(tab, 'From', '');
    await expect.poll(() => chips(tab)).toEqual(['age ≤ 25, or missing']);
    await expect.poll(() => rows(tab)).toEqual(['2 12 NA', '3 13 10']);
    await type(tab, 'To', '');
    await expect.poll(async () => (await rows(tab)).length).toBe(4);
    expect(await missing.isChecked()).toBe(true);
    expect(await chips(tab)).toEqual([]);
    expect(await status(tab)).toMatch(/^4 rows/);

    await missing.click();
    await expect.poll(() => chips(tab)).toEqual(['age not missing']);
    await expect.poll(async () => (await rows(tab)).length).toBe(3);
    await values.click();
    await expect.poll(() => chips(tab)).toEqual(['age nothing']);
    await missing.click();
    await expect.poll(() => chips(tab)).toEqual(['age missing']);
    await expect.poll(() => rows(tab)).toEqual(['2 12 NA']);
    // A bound is about values.
    await type(tab, 'From', '20');
    await expect.poll(() => chips(tab)).toEqual(['age ≥ 20']);
    expect(await values.isChecked()).toBe(true);
    await tab.close();
  });

  test.concurrent('a bound that cannot be read says why', async ({ expect }) => {
    const tab = await open('ages.rds', rds(frame(4, ...AGES)));
    await header(tab, 'age').waitFor();
    const before = await rows(tab);
    await openMenu(tab, 'age');
    await type(tab, 'From', 'abc');
    const from = tab.getByLabel('From', { exact: true });
    const reason = tab.locator('.menu-wrong');
    await expect.poll(() => reason.allInnerTexts()).toEqual(['Not a number, such as 12.5']);
    const isWrong = () => from.getAttribute('aria-invalid');
    expect(await isWrong()).toBe('true');
    expect(await rows(tab)).toEqual(before);
    expect(await chips(tab)).toEqual([]);
    expect(await tab.getByRole('checkbox', { name: 'Missing' }).isChecked()).toBe(true);
    expect(await tab.locator('.notice').count()).toBe(0);
    // It is still there, and still wrong.
    await tab.getByRole('button', { name: 'Descending' }).click();
    await tab.locator('[aria-sort=descending]').waitFor();
    expect([await from.inputValue(), await isWrong()]).toEqual(['abc', 'true']);
    await type(tab, 'To', 'def');
    await expect.poll(() => reason.count()).toBe(2);

    await tab.keyboard.press('Escape');
    const notice = tab.locator('.notice');
    await expect
      .poll(() => notice.allInnerTexts())
      .toEqual(['The rows have not changed. Not a number, such as 12.5.']);
    await openMenu(tab, 'age');
    expect([await from.inputValue(), await isWrong()]).toEqual(['', 'false']);
    expect(await notice.count()).toBe(0);
    await type(tab, 'From', '20');
    await expect.poll(() => chips(tab)).toEqual(['age ≥ 20']);
    await tab.close();
  });

  test.concurrent('what is typed counts when the menu closes', async ({ expect }) => {
    const tab = await open('ages.rds', rds(frame(4, ...AGES)));
    await header(tab, 'age').waitFor();
    await openMenu(tab, 'age');
    await tab.getByLabel('From', { exact: true }).click();
    await tab.keyboard.type('20');
    await tab.keyboard.press('Escape');
    await expect.poll(() => chips(tab)).toEqual(['age ≥ 20']);
    await openMenu(tab, 'id');
    await tab.getByLabel('To', { exact: true }).click();
    await tab.keyboard.type('11');
    await tab.locator('.status').click({ force: true });
    await expect.poll(() => chips(tab)).toEqual(['age ≥ 20', 'id ≤ 11']);
    await expect.poll(() => rows(tab)).toEqual(['1 11 30']);
    await tab.close();
  });

  test.concurrent('a field shows a whole date with its time', async ({ expect }) => {
    const times = [
      ...[782, 2, 1_704_067_200, 1_735_669_805],
      ...[...attribute('class', texts('POSIXct', 'POSIXt')), 254],
    ];
    const tab = await open('times.rds', rds(frame(2, ['at', times], ['n', numbers(2)])));
    await header(tab, 'at').waitFor();
    for (const [column, bounds, lines] of [
      ['n', ['1', '2'], 1],
      ['at', ['2024-01-01 00:00:00', '2024-12-31 18:30:05'], 2],
    ] as const) {
      await openMenu(tab, column);
      const fields = await tab.locator('.menu-bounds input').evaluateAll((inputs) =>
        inputs.map((input) => {
          const { font, paddingLeft } = getComputedStyle(input);
          const context = document.createElement('canvas').getContext('2d');
          const text = input.getAttribute('placeholder') ?? '';
          if (context) context.font = font;
          const width = context?.measureText(text).width ?? 0;
          const isWhole = width <= input.clientWidth - 2 * Number.parseFloat(paddingLeft);
          return { text, isWhole, y: input.getBoundingClientRect().y };
        })
      );
      expect(fields.map(({ text }) => text)).toEqual(bounds);
      expect(fields.map(({ isWhole }) => isWhole)).toEqual([true, true]);
      expect(new Set(fields.map(({ y }) => y)).size).toBe(lines);
      await tab.keyboard.press('Escape');
    }
    await tab.close();
  });

  test.concurrent('what is selected in a field is copied, not the cell', async ({ expect }) => {
    const tab = await open('ages.rds', rds(frame(4, ...AGES)));
    await cell(tab, '14').click();
    await expect.poll(() => status(tab)).toContain('id[4] 14');
    await openMenu(tab, 'age');
    await type(tab, 'From', '20');
    for (const key of ['Control+a', 'Control+c', 'Escape']) await tab.keyboard.press(key);
    await tab.locator('dialog').waitFor({ state: 'detached' });
    await expect.poll(() => clipboard(tab)).toBe('20');
    await tab.close();
  });

  test.concurrent('a chip opens its filter, or removes it', async ({ expect }) => {
    const tab = await open('ages.rds', rds(frame(4, ...AGES)));
    await header(tab, 'age').waitFor();
    const filter = async (column: string, from: string) => {
      await openMenu(tab, column);
      await type(tab, 'From', from);
      await tab.keyboard.press('Escape');
      await tab.locator('.chip', { hasText: `${column} ≥ ${from}` }).waitFor();
    };
    await filter('age', '20');
    await filter('id', '12');
    expect(await chips(tab)).toEqual(['age ≥ 20', 'id ≥ 12']);
    await expect.poll(() => rows(tab)).toEqual(['4 14 30']);

    await tab.getByRole('button', { name: 'age ≥ 20' }).click();
    await tab.getByRole('dialog', { name: 'age', exact: true }).waitFor();
    await expect.poll(() => tab.getByLabel('From', { exact: true }).inputValue()).toBe('20');
    await type(tab, 'From', '30');
    await expect.poll(() => chips(tab)).toEqual(['age ≥ 30', 'id ≥ 12']);
    await tab.keyboard.press('Escape');
    await expect.poll(() => menu(tab)).toEqual(['', 'age ≥ 30']);
    await tab.keyboard.press('Enter');
    await tab.getByLabel('From', { exact: true }).waitFor();
    await type(tab, 'From', '');
    await expect.poll(() => chips(tab)).toEqual(['id ≥ 12']);
    await tab.keyboard.press('Escape');
    // Its chip is not there any more.
    await expect.poll(() => menu(tab)).toEqual(['', 'grid']);

    await tab.getByRole('button', { name: 'Remove the filter on id' }).click();
    await expect.poll(async () => (await rows(tab)).length).toBe(4);
    expect(await chips(tab)).toEqual([]);
    expect((await menu(tab))[1]).toBe('grid');
    await filter('age', '20');
    await filter('id', '12');
    await tab.getByRole('button', { name: 'Clear filters' }).click();
    await expect.poll(async () => (await rows(tab)).length).toBe(4);
    expect(await chips(tab)).toEqual([]);
    expect((await menu(tab))[1]).toBe('grid');
    await tab.close();
  });

  test.concurrent('the selected cell stays while its row is there', async ({ expect }) => {
    const tab = await open('ages.rds', rds(frame(4, ...AGES)));
    await cell(tab, '14').click();
    await openMenu(tab, 'age');
    await type(tab, 'From', '20');
    await expect.poll(async () => (await rows(tab)).length).toBe(2);
    expect(await selected(tab)).toBe('14');
    expect(await status(tab)).toContain('id[4] 14');
    await type(tab, 'To', '25');
    await expect.poll(async () => (await rows(tab)).length).toBe(0);
    expect(await status(tab)).not.toContain('id[');
    await type(tab, 'To', '');
    await expect.poll(async () => (await rows(tab)).length).toBe(2);
    expect(await tab.locator('[aria-selected=true]').count()).toBe(0);
    await tab.close();
  });

  test.concurrent('a filter starts from the first row', async ({ expect }) => {
    const tab = await open('long.rds', rds(named(1000, 'x')));
    await cell(tab, '1').first().click();
    await tab.keyboard.press('Control+End');
    await expect.poll(() => status(tab)).toContain('x[1000] 1000');
    await openMenu(tab, 'x');
    await type(tab, 'From', '101');
    await expect.poll(async () => (await rows(tab))[0]).toBe('101 101');
    expect(await status(tab)).toMatch(/^900 of 1,000 rows/);
    await tab.close();
  });

  test.concurrent('without any row, the filters can still be changed', async ({ expect }) => {
    const tab = await open('ages.rds', rds(frame(4, ...AGES)));
    await header(tab, 'age').waitFor();
    await openMenu(tab, 'id');
    await type(tab, 'From', '100');
    const empty = tab.getByText('No row matches these filters.');
    await empty.waitFor();
    expect(await status(tab)).toMatch(/^0 of 4 rows/);
    const keys = tab.keyboard;
    await keys.press('Escape');
    for (const key of ['ArrowDown', 'ArrowRight', 'PageDown', 'End']) await keys.press(key);
    await keys.press('Alt+ArrowDown');
    await tab.getByRole('dialog', { name: 'age', exact: true }).waitFor();
    await keys.press('Escape');
    await empty.getByRole('button', { name: 'Clear filters' }).click();
    await expect.poll(async () => (await rows(tab)).length).toBe(4);
    expect(await empty.count()).toBe(0);
    expect((await menu(tab))[1]).toBe('grid');
    // A table can be empty without any filter.
    await show(tab, 'ages.rds', rds(frame(0, ['x', integers()])));
    await header(tab, 'x').waitFor();
    expect(await empty.count()).toBe(0);
    await tab.close();
  });

  test.concurrent('a column of complex numbers has ticks only', async ({ expect }) => {
    const tab = await open('waves.rds', rds(frame(2, ['wave', [15, 2, 1, 2, 3, 4]])));
    await header(tab, 'wave').waitFor();
    await openMenu(tab, 'wave');
    expect(await tab.getByLabel('From', { exact: true }).count()).toBe(0);
    const address = tab.url();
    await tab.keyboard.press('Shift+Tab');
    for (const key of ['Shift+Tab', 'Enter', 'Space']) await tab.keyboard.press(key);
    await expect.poll(() => chips(tab)).toEqual(['wave missing']);
    expect(tab.url()).toBe(address);
    await tab.close();
  });

  /** What the list of values shows: its ticks, its counts and the rest. */
  const choices = (tab: Page) =>
    tab.evaluate(() =>
      [...document.querySelectorAll('.choice-lines > *')].map((line) => {
        const box = line.querySelector('input');
        const tick = box && (box.indeterminate ? '~' : box.checked ? '+' : '-');
        const texts = [...line.childNodes].map(({ textContent }) => textContent?.trim());
        return [tick, ...texts].filter(Boolean).join(' ');
      })
    );
  const TOWNS = ['Paris', 'Lyon', 'Saint-Denis', 'saintes', 'Nice', 'Brest', 'Lille', 'Nantes'];
  /** Paris twice, the other ones once, and a missing one. */
  const towns = () => {
    const values = ['Paris', ...TOWNS, 'Toulon', 'Rennes', 'Metz'];
    const column: Lines = [16, values.length + 1, ...texts(...values).slice(2), 9, -1];
    return rds(frame(values.length + 1, ['town', column]));
  };

  test.concurrent('a short list has a tick for each value', async ({ expect }) => {
    const levels = attribute('levels', texts('low', 'mid', 'high'));
    const kind = attribute('class', texts('factor'));
    const level: Lines = [781, 4, 3, 1, 3, 'NA', ...levels, ...kind, 254];
    const tab = await open('levels.rds', rds(frame(4, ['level', level], ['n', numbers(4)])));
    await header(tab, 'level').waitFor();
    await openMenu(tab, 'level');
    // In the order of the levels.
    expect(await choices(tab)).toEqual(['+ low 1', '+ high 2']);
    for (const [name, chip, count] of [
      ['high', 'level all but high', 2],
      ['low', 'level missing', 1],
      ['low', 'level low, or missing', 2],
      ['Missing', 'level low', 1],
      ['high', 'level not missing', 3],
      ['Missing', undefined, 4],
      ['Missing', 'level not missing', 3],
      ['low', 'level all but low, not missing', 2],
    ] as const) {
      await tab.getByRole('checkbox', { name }).click();
      await expect.poll(() => chips(tab)).toEqual(chip ? [chip] : []);
      await expect.poll(async () => (await rows(tab)).length).toBe(count);
    }
    expect(await choices(tab)).toEqual(['- low 1', '+ high 2']);
    await tab.close();
  });

  test.concurrent('a long list is searched, then kept', async ({ expect }) => {
    const tab = await open('towns.rds', towns());
    await header(tab, 'town').waitFor();
    await openMenu(tab, 'town');
    expect((await choices(tab)).slice(0, 3)).toEqual(['+ All 11 values', '+ Paris 2', '+ Brest 1']);
    await tab.getByLabel('Find a value').click();
    await tab.keyboard.type('SAINT');
    const found = ['+ Saint-Denis 1', '+ saintes 1', '2 values'];
    const keep = 'Keep all that contain “SAINT” Enter';
    await expect.poll(() => choices(tab)).toEqual([keep, ...found]);
    // To find is not to filter.
    expect(await chips(tab)).toEqual([]);
    await tab.keyboard.press('Enter');
    await expect.poll(() => chips(tab)).toEqual(['town contains “SAINT”']);
    await expect.poll(() => rows(tab)).toEqual(['4 Saint-Denis', '5 saintes']);
    expect(await choices(tab)).toEqual(found);
    expect(await tab.getByRole('checkbox', { name: 'Missing' }).isChecked()).toBe(false);

    await tab.getByRole('checkbox', { name: 'saintes' }).click();
    await expect.poll(() => chips(tab)).toEqual(['town Saint-Denis']);
    await tab.getByLabel('Find a value').fill('');
    await expect.poll(async () => (await choices(tab))[0]).toBe('~ All 11 values');
    for (const name of ['Lyon', 'Nice']) await tab.getByRole('checkbox', { name }).click();
    await expect.poll(() => chips(tab)).toEqual(['town Saint-Denis, Lyon and 1 more']);
    for (const chip of ['town not missing', 'town nothing']) {
      await tab.getByRole('checkbox', { name: 'All' }).click();
      await expect.poll(() => chips(tab)).toEqual([chip]);
    }
    expect((await choices(tab)).slice(0, 2)).toEqual(['- All 11 values', '- Paris 2']);
    await tab.close();
  });

  test.concurrent('a level can be NA', async ({ expect }) => {
    const levels = attribute('levels', [16, 2, ...text('<NA>'), 9, -1]);
    const kind = attribute('class', texts('factor'));
    const level: Lines = [781, 4, 1, 2, 2, 'NA', ...levels, ...kind, 254];
    const tab = await open('levels.rds', rds(frame(4, ['level', level])));
    await header(tab, 'level').waitFor();
    await openMenu(tab, 'level');
    expect(await choices(tab)).toEqual(['+ <NA> 1', '+ <NA> 2']);
    const names = tab.locator('.choice-lines .tick-text');
    expect(await names.nth(0).locator('.is-missing').count()).toBe(0);
    expect(await names.nth(1).locator('.is-missing').count()).toBe(1);
    await names.nth(1).click();
    await expect.poll(() => choices(tab)).toEqual(['+ <NA> 1', '- <NA> 2']);
    await expect.poll(async () => (await rows(tab)).length).toBe(2);
    await names.nth(0).click();
    await expect.poll(() => chips(tab)).toEqual(['level missing']);
    await names.nth(1).click();
    await expect.poll(async () => (await rows(tab)).length).toBe(3);

    const many = attribute('levels', [16, 12, ...series('x', 11).flatMap(text), 9, -1]);
    const codes = [781, 12, ...Array.from({ length: 12 }, (_, i) => i + 1)];
    await show(tab, 'many.rds', rds(frame(12, ['one', [...codes, ...many, ...kind, 254]])));
    await header(tab, 'one').waitFor();
    await openMenu(tab, 'one');
    const field = tab.getByLabel('Find a value');
    await field.fill('x');
    await field.press('Enter');
    await expect.poll(() => chips(tab)).toEqual(['one contains “x”']);
    await field.fill('');
    await expect.poll(async () => (await choices(tab)).at(-1)).toBe('- <NA> 1');
    await tab.close();
  });

  test.concurrent('an empty text has a name', async ({ expect }) => {
    const tab = await open('notes.rds', rds(frame(3, ['note', texts('', 'seen', '')])));
    await header(tab, 'note').waitFor();
    await openMenu(tab, 'note');
    expect(await choices(tab)).toEqual(['+ empty text 2', '+ seen 1']);
    await tab.getByRole('checkbox', { name: 'empty text' }).click();
    await expect.poll(() => chips(tab)).toEqual(['note all but empty text']);
    await expect.poll(() => rows(tab)).toEqual(['2 seen']);
    await tab.close();
  });

  test.concurrent('ticks that are found do not decide for the others', async ({ expect }) => {
    const tab = await open('towns.rds', towns());
    await header(tab, 'town').waitFor();
    await openMenu(tab, 'town');
    await tab.getByLabel('Find a value').fill('saint');
    await expect.poll(async () => (await choices(tab)).length).toBe(4);
    for (const name of ['saintes', 'Saint-Denis']) await tab.getByLabel(name).click();
    await expect.poll(() => chips(tab)).toEqual(['town all but saintes, Saint-Denis']);
    await tab.close();
  });

  test.concurrent('a text that is kept comes back with its menu', async ({ expect }) => {
    const tab = await open('towns.rds', towns());
    await header(tab, 'town').waitFor();
    await openMenu(tab, 'town');
    await tab.getByLabel('Find a value').fill('saint');
    await tab.getByRole('button', { name: 'Keep all that contain “saint”' }).click();
    await tab.locator('.chip').waitFor();
    await tab.keyboard.press('Escape');
    await openMenu(tab, 'town');
    const field = tab.getByLabel('Find a value');
    expect(await field.inputValue()).toBe('saint');
    expect((await choices(tab)).length).toBe(3);
    // Another text only shows what it finds.
    await field.fill('is');
    await expect.poll(async () => (await choices(tab))[1]).toBe('- Paris 2');
    // What is missing was wanted back.
    await tab.getByRole('checkbox', { name: 'Missing' }).click();
    await field.press('Enter');
    await expect.poll(() => chips(tab)).toEqual(['town contains “is”, or missing']);
    await field.fill('');
    await field.press('Enter');
    await expect.poll(() => chips(tab)).toEqual([]);
    await expect.poll(async () => (await choices(tab))[0]).toBe('+ All 11 values');
    expect(await tab.getByRole('checkbox', { name: 'Missing' }).isChecked()).toBe(true);
    await tab.close();
  });

  test.concurrent('the arrows go through a long list, and Tab jumps over it', async ({
    expect,
  }) => {
    const tab = await open('towns.rds', towns());
    await header(tab, 'town').waitFor();
    await openMenu(tab, 'town');
    // They do not scroll the list too.
    const scrolling = await tab.evaluateHandle(() => {
      const keys: string[] = [];
      addEventListener('keydown', ({ key, defaultPrevented }) => {
        if (key.startsWith('Arrow') && !defaultPrevented) keys.push(key);
      });
      return keys;
    });
    for (const [key, focus] of [
      ['Shift+Tab', 'Missing1'],
      ['Shift+Tab', 'All11 values'],
      ['ArrowDown', 'Paris2'],
      ['ArrowDown', 'Brest1'],
      ['Tab', 'Missing1'],
      ['Tab', 'Ascending'],
      ['Shift+Tab', 'Missing1'],
      ['Shift+Tab', 'All11 values'],
      ['ArrowUp', ''],
      ['ArrowUp', ''],
      ['ArrowDown', 'All11 values'],
      ['ArrowDown', 'Paris2'],
    ] as const) {
      await tab.keyboard.press(key);
      expect((await menu(tab))[1]).toBe(focus);
    }
    expect(await scrolling.jsonValue()).toEqual([]);
    await tab.keyboard.press('Space');
    await expect.poll(() => chips(tab)).toEqual(['town all but Paris']);
    await tab.close();
  });

  test.concurrent('only the last text that is typed is looked for', async ({ expect }) => {
    const tab = await open('towns.rds', towns());
    await header(tab, 'town').waitFor();
    await openMenu(tab, 'town');
    await tab.evaluate(() => page.hold('values'));
    await tab.getByLabel('Find a value').click();
    await tab.keyboard.type('nant');
    // The old list stays, and says what it is.
    expect((await choices(tab))[0]).toBe('+ All 11 values');
    expect(await tab.evaluate(() => page.accept())).toBe(1);
    await expect.poll(async () => (await choices(tab)).slice(1)).toEqual(['+ Nantes 1', '1 value']);
    await tab.close();
  });

  test.concurrent('a tick does not bring back a text that was left', async ({ expect }) => {
    const tab = await open('towns.rds', towns());
    await header(tab, 'town').waitFor();
    await openMenu(tab, 'town');
    const field = tab.getByLabel('Find a value');
    await field.fill('saint');
    await field.press('Enter');
    await tab.locator('.chip').waitFor();
    await tab.evaluate(() => page.hold('values'));
    for (const name of ['saintes', 'Saint-Denis']) await tab.getByLabel(name).click();
    await field.fill('nant');
    await field.press('Enter');
    await expect.poll(() => chips(tab)).toEqual(['town contains “nant”']);
    await tab.evaluate(() => page.accept());
    await expect.poll(async () => (await choices(tab))[0]).toBe('+ Nantes 1');
    expect(await chips(tab)).toEqual(['town contains “nant”']);
    await tab.close();
  });

  test.concurrent('a list that is too long says it', async ({ expect }) => {
    const names = Array.from({ length: 1200 }, (_, i) => `town ${i}`);
    const tab = await open('towns.rds', rds(frame(1201, ['town', texts('last', ...names)])));
    await header(tab, 'town').waitFor();
    await openMenu(tab, 'town');
    const most = 'The 1,000 most frequent';
    expect((await choices(tab)).at(-1)).toBe(`${most}. Type to find the others.`);
    // Each tick counts, even if the rest is not in the list.
    await tab.getByRole('checkbox', { name: 'last' }).click();
    await expect.poll(() => chips(tab)).toEqual(['town all but last']);
    const field = tab.getByLabel('Find a value');
    await field.fill('town');
    await field.press('Enter');
    await expect.poll(() => chips(tab)).toEqual(['town contains “town”']);
    await expect.poll(async () => (await choices(tab)).at(-1)).toBe(`${most} of 1,200 values`);
    const first = tab.getByRole('checkbox', { name: 'town 0 1', exact: true });
    for (const _ of [1, 2]) {
      await first.click();
      const alert = 'Too many values contain “town” to tick them one by one.';
      await expect.poll(() => tab.getByRole('alert').innerText()).toBe(alert);
      expect(await first.isChecked()).toBe(true);
    }
    expect(await chips(tab)).toEqual(['town contains “town”']);
    await tab.close();
  });

  const filterButton = (tab: Page) => tab.getByRole('button', { name: 'Filter', exact: true });

  test.concurrent('a filter can start from the name of a column', async ({ expect }) => {
    const items: Lines = [19, 4, ...Array.from({ length: 4 }, () => numbers(2)).flat()];
    const [id, age] = AGES;
    const columns: (typeof AGES)[0][] = [
      id,
      ['gems', items],
      age,
      ['AGED', numbers(4)],
      ['notes', items],
    ];
    const tab = await open('ages.rds', rds(frame(4, ...columns)));
    await header(tab, 'age').waitFor();
    expect(await tab.getByRole('button', { name: 'Clear filters' }).count()).toBe(0);
    await filterButton(tab).click();
    const all = ['id int', 'gems list', 'age int', 'AGED int', 'notes list'];
    await expect.poll(() => choices(tab)).toEqual(all);
    expect(await tab.locator('.choice-line:disabled').allInnerTexts()).toHaveLength(2);
    await tab.keyboard.type('Ge');
    const found = ['gems list', 'age int', 'AGED int', '3 columns'];
    await expect.poll(() => choices(tab)).toEqual(found);
    await tab.keyboard.press('Enter');
    await tab.getByRole('dialog', { name: 'age', exact: true }).waitFor();
    await type(tab, 'From', '20');
    await expect.poll(() => chips(tab)).toEqual(['age ≥ 20']);
    // The key that chooses a column does not press the first button of its menu.
    expect(await tab.locator('[aria-sort]').count()).toBe(0);
    await tab.keyboard.press('Escape');
    await expect.poll(() => menu(tab)).toEqual(['', 'Filter']);

    // With the keys only, over what cannot be chosen.
    await tab.keyboard.press('Enter');
    await expect.poll(async () => (await choices(tab)).length).toBe(5);
    for (const [key, focus] of [
      ['ArrowDown', 'idint'],
      ['ArrowDown', 'ageint'],
      ['Tab', 'AGEDint'],
      ['Tab', ''],
      ['Shift+Tab', 'AGEDint'],
    ] as const) {
      await tab.keyboard.press(key);
      expect((await menu(tab))[1]).toBe(focus);
    }
    await tab.keyboard.press('Enter');
    await tab.getByRole('dialog', { name: 'AGED', exact: true }).waitFor();
    await tab.getByRole('checkbox', { name: 'Missing' }).waitFor();
    expect(await tab.locator('[aria-sort]').count()).toBe(0);
    await tab.keyboard.press('Escape');
    await expect.poll(() => menu(tab)).toEqual(['', 'Filter']);
    await tab.close();
  });

  test.concurrent('a vector has only one column to filter', async ({ expect }) => {
    const tab = await open('ages.rds', rds(integers(30, 10)));
    await cell(tab, '30').waitFor();
    await filterButton(tab).click();
    await tab.getByRole('dialog', { name: 'ages', exact: true }).waitFor();
    await show(tab, 'all.rds', rds(list({ one: numbers(3) })));
    await tab.locator('.list').waitFor();
    expect(await filterButton(tab).count()).toBe(0);
    await show(tab, 'none.rds', rds(frame(3)));
    await expect.poll(() => status(tab)).toContain('3 rows · 0 columns');
    expect(await filterButton(tab).count()).toBe(0);
    await tab.close();
  });

  test.concurrent('a column is found among thousands', async ({ expect }) => {
    const names = series('gene', 12_000);
    const wide = table(Object.fromEntries(names.map((name) => [name, Int32Array.of(1, 2)])));
    const tab = await open('genes.rds', wide);
    await header(tab, 'gene1').waitFor();
    await filterButton(tab).click();
    const last = 'The first 1,000 of 12,000 columns';
    await expect.poll(async () => (await choices(tab)).at(-1)).toBe(last);
    expect((await choices(tab)).length).toBe(1001);
    await tab.keyboard.type('gene11999');
    await expect.poll(() => choices(tab)).toEqual(['gene11999 int', '1 column']);
    await tab.keyboard.press('Enter');
    await tab.getByLabel('From', { exact: true }).waitFor();
    await type(tab, 'From', '2');
    await expect.poll(() => chips(tab)).toEqual(['gene11999 ≥ 2']);
    await tab.keyboard.press('Escape');
    await tab.evaluate(() => page.refuse('columns', 'tooMuch', true));
    await filterButton(tab).click();
    await expect.poll(() => choices(tab)).toEqual([expect.stringContaining('No room.')]);
    await tab.close();
  });

  test.concurrent('filters follow their columns when the file changes', async ({ expect }) => {
    const [id, age] = AGES;
    const tab = await open('ages.rds', rds(frame(4, id, age)));
    await header(tab, 'age').waitFor();
    for (const [column, from] of [
      ['age', '20'],
      ['id', '12'],
    ] as const) {
      await openMenu(tab, column);
      await type(tab, 'From', from);
      await tab.keyboard.press('Escape');
      await tab.locator('.chip', { hasText: column }).waitFor();
    }
    const notice = tab.locator('.notice');
    await show(tab, 'ages.rds', rds(frame(4, age, ['new', numbers(4)], id)));
    await expect.poll(() => rows(tab)).toEqual(['4 30 4 14']);
    expect(await chips(tab)).toEqual(['age ≥ 20', 'id ≥ 12']);
    expect(await notice.count()).toBe(0);
    // The same name, but texts.
    await show(tab, 'ages.rds', rds(frame(4, age, ['id', texts('a', 'b', 'c', 'd')])));
    await expect.poll(() => chips(tab)).toEqual(['age ≥ 20']);
    await expect.poll(() => rows(tab)).toEqual(['1 30 a', '4 30 d']);
    expect(await notice.innerText()).toBe(GONE);
    await header(tab, 'age').click();
    await tab.locator('[aria-sort]').waitFor();
    expect(await notice.count()).toBe(0);
    await show(tab, 'ages.rds', rds(frame(4, id)));
    await expect.poll(async () => (await rows(tab)).length).toBe(4);
    expect(await notice.innerText()).toBe(GONE);
    expect(await chips(tab)).toEqual([]);
    await tab.close();
  });

  test.concurrent('filters stay when only the order is lost', async ({ expect }) => {
    const [id, age] = AGES;
    const tab = await open('ages.rds', rds(frame(4, id, age)));
    await header(tab, 'id').click();
    await openMenu(tab, 'age');
    await type(tab, 'From', '20');
    await expect.poll(async () => (await rows(tab)).length).toBe(2);
    const many = [19, 4, ...integers(1), ...integers(2), ...integers(3), ...integers(4)];
    await show(tab, 'ages.rds', rds(frame(4, ['id', many], age)));
    await expect.poll(() => rows(tab)).toEqual(['1 1 30', '4 4 30']);
    expect(await chips(tab)).toEqual(['age ≥ 20']);
    expect(await tab.locator('.notice').count()).toBe(0);
    await tab.close();
  });

  test.concurrent('a table whose filters are refused is shown without them', async ({ expect }) => {
    const tab = await open('two.RData', rdata({ ages: frame(4, ...AGES), other: numbers(3) }));
    await line(tab, 'ages').click();
    await header(tab, 'age').waitFor();
    await openMenu(tab, 'age');
    await type(tab, 'From', '20');
    await tab.keyboard.press('Escape');
    await expect.poll(() => chips(tab)).toEqual(['age ≥ 20']);
    for (let i = 0; i < 2; i++) {
      await line(tab, 'other').click();
      await expect.poll(() => status(tab)).toMatch(/^3 values/);
      await tab.evaluate(() => page.refuse('arrange', 'tooMuch', true));
      await line(tab, 'ages').click();
      await expect.poll(async () => (await rows(tab)).length).toBe(4);
      expect(await chips(tab)).toEqual([]);
      expect(await tab.locator('.notice').innerText()).toBe(GONE);
    }
    await tab.close();
  });

  test.concurrent('a click opens the menu, or closes it', async ({ expect }) => {
    const tab = await open('ages.rds', rds(named(50, ...series('x', 30))));
    await header(tab, 'x1').waitFor();
    const dialog = tab.locator('dialog');
    // The last one on the screen.
    const at = await tab.evaluate(() => {
      const boxes = [...document.querySelectorAll('.title-menu')].map((button) =>
        button.getBoundingClientRect()
      );
      const { x = 0, y = 0 } = boxes.filter(({ right }) => right < innerWidth - 20).at(-1) ?? {};
      return { x: x + 8, y: y + 8 };
    });
    const click = () => tab.mouse.click(at.x, at.y);
    await click();
    await dialog.waitFor();
    // All of it is in the page.
    expect(await tab.evaluate(findProblems)).toEqual([]);
    await dialog.getByText('integer').click();
    expect(await dialog.count()).toBe(1);
    await tab.mouse.wheel(300, 300);
    await click();
    await expect.poll(() => dialog.count()).toBe(0);
    expect(await tab.locator('[aria-sort]').count()).toBe(0);
    await click();
    await dialog.waitFor();
    // Another one opens before the browser says that the first one is closed.
    await tab.evaluate(() => {
      document.querySelector('dialog')?.close();
      document.querySelector<HTMLElement>('.title-menu')?.click();
    });
    await tab.evaluate(() => new Promise((resolve) => setTimeout(resolve, 100)));
    await tab.getByRole('dialog', { name: 'x1', exact: true }).waitFor({ timeout: 1000 });
    await tab.setViewportSize({ width: 700, height: 500 });
    await expect.poll(() => dialog.count()).toBe(0);
    expect((await menu(tab))[1]).toBe('grid');
    await tab.close();
  });

  test.concurrent('only what is around the menu closes it', async ({ expect }) => {
    const tab = await open('ages.rds', rds(frame(4, ...AGES)));
    await cell(tab, '10').click();
    await tab.keyboard.press('Alt+ArrowDown');
    await tab.getByRole('checkbox', { name: 'Missing' }).waitFor();
    const dialog = tab.locator('dialog');
    const { x = 0, y = 0, width = 0 } = (await dialog.boundingBox()) ?? {};
    // Its border, then its title.
    await tab.mouse.click(x, y + 60);
    await tab.mouse.click(x + width - 20, y + 20);
    await tab.keyboard.press('Shift+Tab');
    await expect.poll(async () => (await menu(tab))[1]).toBe('Missing1');
    await tab.mouse.click(x + width + 20, y + 20);
    await expect.poll(() => menu(tab)).toEqual(['', 'grid']);
    await tab.close();
  });

  test.concurrent('Alt and an arrow find a column that is not on the screen', async ({
    expect,
  }) => {
    const tab = await open('wide.rds', rds(named(100, ...series('x', 120))));
    await header(tab, 'x1').waitFor();
    await tab.focus('[role=grid]');
    const chosen = tab.locator('[aria-selected=true]');
    // VS Code goes back with it.
    await tab.keyboard.press('Alt+ArrowLeft');
    expect(await chosen.count()).toBe(0);
    await cell(tab, '2').first().click();
    for (const end of [
      [3000, 0],
      [0, 3000],
      [Number.MAX_SAFE_INTEGER, 0],
    ] as const) {
      await tab.evaluate(
        ([left, top]) => document.querySelector('[role=grid]')?.scrollTo(left, top),
        end
      );
      await expect.poll(() => chosen.count()).toBe(0);
      await tab.keyboard.press('Alt+ArrowDown');
      const dialog = tab.getByRole('dialog', { name: 'x1', exact: true });
      await dialog.waitFor();
      const [left, right] = [dialog, header(tab, 'x1')].map((at) => at.boundingBox());
      expect((await left)?.x).toBe((await right)?.x);
      await tab.keyboard.press('Escape');
      await expect.poll(() => selected(tab)).toBe('2');
    }
    await tab.close();
  });

  test.concurrent('a menu that has not come yet is forgotten', async ({ expect }) => {
    const tab = await open('wide.rds', rds(named(100, ...series('x', 120))));
    await cell(tab, '2').first().click();
    const grid = tab.getByRole('grid');
    const goTo = (left: number) => grid.evaluate((grid, left) => grid.scrollTo(left, 0), left);
    const wheel = async () => {
      await tab.mouse.wheel(4000, 0);
      await expect.poll(() => grid.evaluate((grid) => grid.scrollLeft)).toBeGreaterThan(0);
    };
    const { x = 0, y = 0 } = (await header(tab, 'x1').boundingBox()) ?? {};
    await tab.mouse.move(x + 200, y + 100);
    for (const act of [
      () => tab.keyboard.press('ArrowDown'),
      wheel,
      () => tab.mouse.click(x + 200, y - 20),
    ]) {
      await goTo(6000);
      await expect.poll(() => header(tab, 'x1').count()).toBe(0);
      await tab.evaluate(() => page.hold('columns'));
      await tab.keyboard.press('Alt+ArrowDown');
      await act();
      await tab.evaluate(() => page.accept());
      await goTo(0);
      await header(tab, 'x1').waitFor();
      expect(await tab.locator('dialog').count()).toBe(0);
    }
    // The rows are about to change: the keys wait.
    await tab.evaluate(() => page.hold('rows'));
    await header(tab, 'x1').click();
    await expect.poll(() => tab.locator('.unseen').innerText()).toBe('Sorted by x1, ascending');
    await tab.keyboard.press('Alt+ArrowDown');
    await tab.evaluate(() => page.accept());
    await tab.locator('[aria-sort]').waitFor();
    expect(await tab.locator('dialog').count()).toBe(0);
    await tab.close();
  });

  test.concurrent('a menu says what its buttons have done', async ({ expect }) => {
    const tab = await open('ages.rds', rds(frame(4, ...AGES)));
    await header(tab, 'age').locator('.title-menu').click();
    const news = tab.locator('dialog [role=status]');
    expect(await news.innerText()).toBe('');
    for (const text of ['Sorted by age, ascending', 'In the order of the file']) {
      await tab.getByRole('button', { name: 'Ascending' }).click();
      await expect.poll(() => news.innerText()).toBe(text);
    }
    await type(tab, 'From', '20');
    await expect.poll(() => news.innerText()).toBe('2 of 4 rows');
    // Said next to the field.
    await type(tab, 'To', 'x');
    await tab.getByRole('alert').waitFor();
    expect(await news.innerText()).toBe('2 of 4 rows');
    await tab.evaluate(() => page.refuse('arrange', 'tooMuch'));
    await tab.getByRole('button', { name: 'Ascending' }).click();
    await expect.poll(() => news.innerText()).toBe('The rows have not changed. No room.');
    await tab.close();
  });

  test.concurrent('what is selected keeps its colours under the mouse', async ({ expect }) => {
    const tab = await open('all.RData', rdata({ ages: frame(4, ...AGES), other: numbers(2) }));
    await line(tab, 'ages').click();
    await cell(tab, '12').click();
    const coloursOf = (selector: string) =>
      tab.locator(selector).evaluate((element) => {
        const { color, backgroundColor } = getComputedStyle(element);
        return [color, backgroundColor];
      });
    const check = async (selector: string) => {
      for (const colorScheme of ['light', 'dark'] as const) {
        await tab.emulateMedia({ colorScheme });
        await tab.mouse.move(0, 0);
        const colours = await coloursOf(selector);
        await tab.locator(selector).hover();
        expect(await coloursOf(selector)).toEqual(colours);
      }
    };
    await check('.tree-line[aria-selected=true]');
    await check('.grid-cell[aria-selected=true]');
    await header(tab, 'age').locator('.title-menu').click();
    await tab.getByRole('button', { name: 'Ascending' }).click();
    await check('.menu-orders [aria-pressed=true]');
    await tab.close();
  });

  test.concurrent('the menu gives the exact name of its column', async ({ expect }) => {
    const missing = [9, -1];
    const unreadable = [9, 4, 'caf\\351'];
    const names = ['  two  spaces ', 'x'.repeat(1500), missing, unreadable, 'NA'];
    const columns = names.map((name): [string | Lines, Lines] => [name, integers(1)]);
    const tab = await open('names.rds', rds(frame(1, ...columns)));
    const looks = async (at: Locator) => ({
      text: await at.innerText(),
      style: await at.evaluate((element) => {
        const { color, fontStyle } = getComputedStyle(element);
        return [color, fontStyle, getComputedStyle(element, '::after').content].join();
      }),
    });
    const seen = new Set<string>();
    await header(tab, 'NA').first().waitFor();
    for (let i = 0; i < names.length; i++) {
      await tab.locator(`.grid-head[aria-colindex="${i + 2}"] .title-menu`).click();
      const title = await looks(tab.locator('dialog b'));
      const inHeader = tab.locator(`.grid-head[aria-colindex="${i + 2}"] .title-name`);
      expect(title).toEqual(await looks(inHeader));
      seen.add(Object.values(title).join());
      await tab.getByRole('checkbox', { name: 'Missing' }).click();
      await tab.locator('.chip').waitFor();
      expect(await looks(tab.locator('.chip b'))).toEqual(title);
      await tab.keyboard.press('Escape');
      await expect.poll(() => tab.locator('dialog').count()).toBe(0);
      await tab.getByRole('button', { name: 'Clear filters' }).click();
      await tab.locator('.chip').waitFor({ state: 'detached' });
    }
    expect(seen.size).toBe(names.length);
    await tab.close();
  });

  test.concurrent('a column that cannot be sorted says it', async ({ expect }) => {
    const lists = frame(2, ['x', numbers(2)], ['many', [19, 2, ...numbers(1), ...numbers(2)]]);
    const tab = await open('lists.rds', rds(lists));
    await header(tab, 'many').getByRole('button', { name: 'Menu' }).click();
    const dialog = tab.getByRole('dialog', { name: 'many' });
    await dialog.getByText('R cannot sort a list, nor compare its elements.').waitFor();
    expect(await dialog.getByRole('button').count()).toBe(0);
    await tab.keyboard.press('Tab');
    expect((await menu(tab))[1]).toMatch(/^many list/);
    await tab.keyboard.press('Escape');
    await expect.poll(() => menu(tab)).toEqual(['', 'grid']);
    await tab.close();
  });

  test.concurrent('a menu says how R sorts texts', async ({ expect }) => {
    const tab = await open('people.rds', rds(frame(2, ['who', texts('ana', 'Zoe')])));
    await header(tab, 'who').getByRole('button', { name: 'Menu' }).click();
    const note = 'Capitals first, accents last, as arrange() in R';
    await expect.poll(() => tab.locator('.menu-note').innerText()).toBe(note);
    await tab.getByRole('button', { name: 'Ascending' }).click();
    await expect.poll(() => rows(tab)).toEqual(['2 Zoe', '1 ana']);
    await tab.close();
  });

  test.concurrent('a file that changes keeps its order, and the cell its row', async ({
    expect,
  }) => {
    const tab = await open('ages.rds', rds(frame(4, ...AGES)));
    await header(tab, 'age').click();
    await expect.poll(async () => (await rows(tab))[0]).toBe('3 13 10');
    await cell(tab, '14').click();
    const more = frame(
      5,
      ['age', integers(30, 'NA', 10, 5, 7)],
      ['id', integers(11, 12, 13, 14, 15)]
    );
    await show(tab, 'ages.rds', rds(more));
    const sorted = ['4 5 14', '5 7 15', '3 10 13', '1 30 11', '2 NA 12'];
    await expect.poll(() => rows(tab)).toEqual(sorted);
    expect(await selected(tab)).toBe('14');
    await cell(tab, '12').click();
    // R does not sort lists.
    const lists = frame(
      2,
      ['age', [19, 2, ...numbers(1), ...numbers(2)]],
      ['id', integers(11, 12)]
    );
    await show(tab, 'ages.rds', rds(lists));
    await expect.poll(async () => (await rows(tab)).length).toBe(2);
    expect(await selected(tab)).toBe('12');
    expect(await tab.locator('[aria-sort]').count()).toBe(0);
    expect(await tab.locator('.can-sort').allInnerTexts()).toEqual([expect.stringMatching(/^id/)]);
    await tab.close();
  });

  test.concurrent('the keys sort, and the selected cell stays', async ({ expect }) => {
    const tab = await open('ages.rds', rds(frame(4, ...AGES)));
    await cell(tab, '11').click();
    for (const key of ['ArrowUp', 'Enter', 'Enter']) await tab.keyboard.press(key);
    await expect.poll(async () => (await rows(tab))[0]).toBe('4 14 30');
    expect(await selected(tab)).toBe('11');
    await expect.poll(() => status(tab)).toContain('id[1] 11');
    await show(tab, 'ages.rds', rds(frame(4, ...[...AGES].reverse())));
    await expect.poll(async () => (await rows(tab))[0]).toBe('4 30 14');
    expect(await tab.locator('.grid-head.is-active').innerText()).toMatch(/^id/);
    await tab.close();
  });

  test.concurrent('a file that changes sorts only the table on the screen', async ({ expect }) => {
    const file = rdata({ one: frame(4, ...AGES), two: frame(4, ...AGES) });
    const tab = await open('ages.RData', file);
    for (const name of ['one', 'two']) {
      await line(tab, name).click();
      await tab.getByRole('grid', { name }).waitFor();
      await cell(tab, '13').click();
      await header(tab, 'age').click();
      await expect.poll(async () => (await rows(tab))[0]).toBe('3 13 10');
    }
    await tab.evaluate(() => {
      page.arranged = 0;
    });
    await show(tab, 'ages.RData', file);
    await expect.poll(() => tab.evaluate(() => page.arranged)).toBe(1);
    await tab.getByRole('grid', { name: 'two' }).waitFor();
    await line(tab, 'one').click();
    await tab.getByRole('grid', { name: 'one' }).waitFor();
    expect((await rows(tab))[0]).toBe('3 13 10');
    expect(await selected(tab)).toBe('13');
    expect(await tab.evaluate(() => page.arranged)).toBe(2);
    await tab.close();
  });

  test.concurrent('a file that cannot be read says why, and what to do', async ({ expect }) => {
    const tab = await open('not-r.rds', fixture('hostile/not-r.rds'));
    expect(await tab.getByRole('heading').innerText()).toBe('This is not an R file');
    await tab.getByRole('button', { name: 'Open With…' }).click();

    await show(tab, 'cut.rds', fixture('hostile/truncated-gzip.rds'));
    expect(await tab.locator('.message').innerText()).toMatch(
      /^This file is incomplete\s+It ends after 4,216 bytes\. Download it or save it again\./
    );
    await tab.getByRole('button', { name: 'Try Again' }).click();
    expect(await tab.evaluate(() => page.calls)).toEqual(['read', 'openWith', 'read', 'read']);

    await show(tab, 'good.rds', valid('data-frame.rds'));
    await cell(tab, 'Ana').waitFor();
    await tab.close();
  });

  test.concurrent('what cannot be read leaves the rest of the file', async ({ expect }) => {
    const tab = await open('both.RData', valid('container-v3-xdr-gzip.RData'));
    await tab.evaluate(() => page.refuse('rows', 'tooMuch'));
    await line(tab, 'people').click();
    await expect
      .poll(() => tab.locator('.notice').allInnerTexts())
      .toEqual(['These cells cannot be shown. No room.']);
    await tab.evaluate(() => page.refuse('table', 'tooMuch'));
    await line(tab, 'numbers').click();
    await tab.getByRole('heading', { name: 'This cannot be shown' }).waitFor();
    expect(await tab.getByRole('treeitem').count()).toBe(2);
    await tab.close();
  });

  test.concurrent('elements that cannot come say why', async ({ expect }) => {
    const tab = await open('lists.RData', lists({ long: 1_200, short: 2 }));
    await tab.evaluate(() => page.refuse('children', 'tooMuch'));
    await tab.locator('.list').getByRole('button', { name: 'Show more' }).click();
    const reason = 'This cannot be shown. No room.';
    await expect.poll(() => tab.locator('.list .notice').innerText()).toBe(reason);
    await line(tab, 'short').focus();
    await tab.keyboard.press('ArrowRight');
    await expect.poll(() => tab.locator('.tree .notice').innerText()).toBe(reason);
    await tab.evaluate(() => page.accept());
    await tab.locator('.list').getByRole('button', { name: 'Show more' }).click();
    await tab.getByRole('button', { name: '[[1200]]' }).waitFor();
    expect(await tab.locator('.list .notice').count()).toBe(0);
    await tab.close();

    const people = frame(3, ['x', numbers(3)], ['inside', named(3, 'y')]);
    const table = await open('both.RData', rdata({ a: numbers(1), people }));
    await table.evaluate(() => page.refuse('children', 'tooMuch'));
    await line(table, 'people').click();
    await expect.poll(() => table.locator('.tree .notice').innerText()).toBe(reason);
    await table.close();
  });

  test.concurrent('a table has an arrow when it holds other tables', async ({ expect }) => {
    const objects = {
      plain: named(2, 'x', 'y'),
      nested: frame(2, ['x', numbers(2)], ['inside', named(2, 'y')]),
      // Columns of different lengths are a list.
      damaged: frame(2, ['x', numbers(2)], ['y', numbers(1)]),
    };
    const tab = await open('tables.RData', rdata(objects));
    const arrow = (name: string) => line(tab, name).getAttribute('aria-expanded');
    expect(await Promise.all(Object.keys(objects).map(arrow))).toEqual([null, 'false', 'false']);
    await line(tab, 'nested').click();
    await line(tab, 'inside').waitFor();
    await line(tab, 'damaged').click();
    await tab.locator('.list').waitFor();
    await line(tab, 'damaged').press('ArrowRight');
    const names = () => tab.locator('.tree-name').allInnerTexts();
    await expect.poll(names).toEqual(['plain', 'nested', 'inside', 'damaged', 'x', 'y']);
    await tab.close();
  });

  test.concurrent('the tree comes with the table, not after', async ({ expect }) => {
    const tab = await openPage();
    const file = rds(frame(2, ['a', numbers(2)], ['inside', named(2, 'b')]));
    const hasTree = await tab.evaluate(
      async ([wasm, file]) => {
        await page.show(wasm, 'nested.rds', file);
        return document.querySelector('.tree') !== null;
      },
      [wasm, file] as const
    );
    expect(hasTree).toBe(true);
    await tab.close();
  });

  test.concurrent('a click draws two lines of the tree, not all of them', async ({ expect }) => {
    const objects = series('n', 50).map((name) => [name, numbers(2)]);
    const tab = await open('many.RData', rdata(Object.fromEntries(objects)));
    await tab.evaluate(() => {
      page.drawn = 0;
    });
    await line(tab, 'n30').click();
    await tab.getByRole('grid', { name: 'n30' }).waitFor();
    expect(await line(tab, 'n30').getAttribute('aria-selected')).toBe('true');
    expect(await tab.evaluate(() => page.drawn)).toBe(2);
    await tab.close();
  });

  test.concurrent('a table inside a large one can be opened', async ({ expect }) => {
    const columns = series('V', 2_100).map((name): [string, Lines] => [name, numbers(2)]);
    const wide = frame(2, ...columns, ['inner', named(2, 'p', 'q')]);
    const tab = await open('wide.rds', rds(wide));
    await line(tab, 'inner').click();
    await tab.getByRole('grid', { name: 'inner' }).waitFor();
    await expect.poll(() => status(tab)).toMatch(/^2 rows · 2 columns/);
    await tab.close();
  });

  test.concurrent('the tree can always be reached with the keyboard', async ({ expect }) => {
    const tab = await open('lists.RData', lists({ a: 2, b: 2 }));
    await line(tab, 'b').click();
    await expect.poll(() => tab.getByRole('treeitem').count()).toBe(4);
    await line(tab, 'b').press('Alt+ArrowLeft');
    expect(await line(tab, 'b').getAttribute('aria-expanded')).toBe('true');
    await tab.getByRole('treeitem', { name: '[[2]]' }).click();
    await line(tab, 'b').focus();
    await tab.keyboard.press('ArrowLeft');
    await expect.poll(() => tab.getByRole('treeitem').count()).toBe(2);
    const stops = tab.locator('[role=treeitem][tabindex="0"]');
    expect(await stops.allInnerTexts()).toEqual([expect.stringMatching(/^b/)]);

    // What is shown goes from inside a closed element to this element.
    await tab.locator('.path').getByRole('button', { name: 'b' }).click();
    await tab.getByRole('treeitem', { name: 'b', selected: true }).waitFor();
    await tab.locator('.list').getByRole('button', { name: '[[1]]' }).click();
    await line(tab, 'b').press('ArrowLeft');
    await expect.poll(() => tab.getByRole('treeitem').count()).toBe(2);
    await line(tab, 'a').click();
    await expect.poll(() => stops.allInnerTexts()).toEqual([expect.stringMatching(/^a/)]);
    await tab.close();
  });

  test.concurrent('when the engine stops, the file can be opened again', async ({ expect }) => {
    const tab = await open('both.RData', valid('container-v3-xdr-gzip.RData'));
    await tab.evaluate(() => page.refuse('table', 'stopped'));
    await line(tab, 'people').click();
    await tab.getByRole('button', { name: 'Try Again' }).waitFor();
    // Not where it stopped.
    await show(tab, 'both.RData', valid('container-v3-xdr-gzip.RData'));
    expect(await line(tab, 'numbers').getAttribute('aria-selected')).toBe('true');
    await tab.close();
  });

  test.concurrent('what has nothing inside says so', async ({ expect }) => {
    const tab = await open('null.rds', valid('null.rds'));
    expect(await tab.locator('.message').innerText()).toMatch(/Nothing inside\s+NULL/);
    await show(tab, 'empty.RData', valid('rdata-empty.RData'));
    expect(await tab.locator('.message').innerText()).toMatch(
      /Nothing inside\s+This file holds no/
    );
    await tab.close();
  });

  test.concurrent('a file that changes keeps its place on the screen', async ({ expect }) => {
    const tab = await open('long.rds', longTable(60_000));
    await cell(tab, '1').click();
    await tab.keyboard.press('Control+ArrowDown');
    await tab.keyboard.press('PageUp');
    const before = tab.locator('[aria-selected=true]');
    const row = Number(await before.innerText());
    expect(row).toBeGreaterThan(59_900);

    await show(tab, 'long.rds', longTable(70_000));
    await expect.poll(() => status(tab)).toContain('70,000 rows');
    await expect.poll(() => status(tab)).toContain(`n[${row}] ${row}`);
    await tab.keyboard.press('ArrowDown');
    await expect.poll(() => status(tab)).toContain(`n[${row + 1}]`);

    // Nothing is lost when it is read before it is whole.
    await show(tab, 'long.rds', longTable(70_000).slice(0, 5_000));
    await tab.getByRole('button', { name: 'Try Again' }).waitFor();
    await show(tab, 'long.rds', longTable(70_000));
    await expect.poll(() => status(tab)).toContain(`n[${row + 1}]`);

    await show(tab, 'long.rds', longTable(100));
    await cell(tab, '100').waitFor();
    expect(await status(tab)).toMatch(/^100 rows · 2 columns\s*1\.4 kB$/);
    await tab.close();
  });

  const widthOf = async (at: Locator) => Math.round((await at.boundingBox())?.width ?? 0);
  /** Whether a text has all the room that it needs. */
  const isWhole = (at: Locator) =>
    at.evaluate((element) => element.scrollWidth <= element.clientWidth);

  /** Drags the edge of a column. A hand also goes up or down. */
  async function widen(at: Locator, by: number, down = 0): Promise<void> {
    const tab = at.page();
    const { x = 0, y = 0, width = 0 } = (await at.boundingBox()) ?? {};
    await tab.mouse.move(x + width - 3, y + 10);
    await tab.mouse.down();
    await tab.mouse.move(x + width - 3 + by, y + 10 + down, { steps: 5 });
    await tab.mouse.up();
  }

  test.concurrent('a file that changes keeps the widths that the user chose', async ({
    expect,
  }) => {
    const tab = await open('a.rds', rds(named(90, 'a', 'b', 'c')));
    const before = await widthOf(header(tab, 'b'));
    await widen(header(tab, 'b'), 90);
    expect(await widthOf(header(tab, 'b'))).toBe(before + 90);
    await tab.locator('.grid-cell').nth(1).click();
    await expect.poll(() => status(tab)).toContain('b[1] 1');

    const first = 'the name that needs more room';
    await show(tab, 'a.rds', rds(named(20_000, first, 'a', 'b', 'c')));
    await expect.poll(() => status(tab)).toContain('20,000 rows');
    await expect.poll(() => widthOf(header(tab, 'b'))).toBe(before + 90);
    expect([await widthOf(header(tab, 'a')), await widthOf(header(tab, 'c'))]).toEqual([
      before,
      before,
    ]);
    expect(await isWhole(header(tab, first).locator('.title-name'))).toBe(true);
    await expect.poll(() => status(tab)).toContain('b[1] 1');
    await tab.keyboard.press('Control+ArrowDown');
    const last = tab.getByRole('rowheader', { name: '20000' });
    await last.waitFor();
    expect(await isWhole(last)).toBe(true);

    // The selected column is not there any more.
    await show(tab, 'a.rds', rds(named(90, 'a', 'c')));
    await expect.poll(() => status(tab)).toMatch(/^90 rows · 2 columns\s*\d+ bytes$/);
    expect(await widthOf(header(tab, 'c'))).toBe(before);
    await tab.close();
  });

  test.concurrent('the other widths are those that the new texts need', async ({ expect }) => {
    const columns = (text: string) =>
      rds(frame(1, ['x', numbers(1)], ['x', numbers(1)], ['t', texts(text)]));
    const tab = await open('a.rds', columns('short'));
    const second = header(tab, 'x').nth(1);
    const before = await widthOf(second);
    await widen(second, 50);

    await show(tab, 'a.rds', columns('a text that needs much more room'));
    const long = cell(tab, 'a text that needs much more room');
    await long.waitFor();
    expect(await isWhole(long)).toBe(true);
    // Two columns have the same name.
    expect(await widthOf(header(tab, 'x').first())).toBe(before);
    expect(await widthOf(second)).toBe(before + 50);
    await tab.close();
  });

  test.concurrent('a table comes back to the same columns', async ({ expect }) => {
    // More than the engine gives at once.
    const names = series('column number ', 1_100);
    const wide = (...more: string[]) =>
      rdata({ other: numbers(3), wide: named(5, ...more, ...names) });
    const tab = await open('wide.RData', wide());
    await line(tab, 'wide').click();
    await tab.getByRole('grid', { name: 'wide' }).focus();
    const shown = () => tab.locator('.title-name').allInnerTexts();
    await tab.keyboard.press('End');
    await expect.poll(async () => (await shown()).at(-1)).toBe('column number 1100');
    for (let i = 0; i < 2; i++) await tab.keyboard.press('ArrowLeft');
    const before = await shown();

    await line(tab, 'other').click();
    await tab.getByRole('grid', { name: 'other' }).waitFor();
    await line(tab, 'wide').click();
    await expect.poll(shown).toEqual(before);
    await show(tab, 'wide.RData', wide('new', 'newer'));
    await expect.poll(() => status(tab)).toContain('1,102 columns');
    await expect.poll(shown).toEqual(before);
    await expect.poll(() => status(tab)).toContain('column number 1098[1]');

    // The start of a table stays its start.
    await tab.getByRole('grid').focus();
    await tab.keyboard.press('Home');
    await expect.poll(async () => (await shown())[0]).toBe('new');
    await show(tab, 'wide.RData', wide('newest', 'new', 'newer'));
    await expect.poll(async () => (await shown())[0]).toBe('newest');
    await tab.close();
  });

  test.concurrent('a file that changes keeps the place in a list', async ({ expect }) => {
    const tab = await open('long.RData', lists({ long: 500 }));
    const top = () => tab.locator('.list').evaluate((list) => list.scrollTop);
    await tab.locator('.list').evaluate((list) => list.scrollTo(0, 3_000));
    await show(tab, 'long.RData', lists({ long: 600 }));
    await expect.poll(() => status(tab)).toContain('600 elements');
    expect(await top()).toBe(3_000);
    await tab.close();
  });

  test.concurrent('a width that changes selects no text', async ({ expect }) => {
    const tab = await open('people.rds', valid('data-frame.rds'));
    await cell(tab, 'Ana').click();
    await expect.poll(() => status(tab)).toContain('name[1] Ana');
    const selection = () => tab.evaluate(() => `${getSelection()}`);
    for (const down of [0, 60, -40]) {
      await widen(header(tab, 'name'), 30, down);
      expect(await selection()).toBe('');
    }
    await header(tab, 'name').locator('.grid-edge').dblclick();
    expect(await selection()).toBe('');
    await tab.keyboard.press('Control+c');
    await expect.poll(() => clipboard(tab)).toBe('Ana');
    await tab.close();
  });

  test.concurrent('a file that changes keeps the object that was shown', async ({ expect }) => {
    const tab = await open('both.RData', valid('container-v2-ascii-gzip.RData'));
    await line(tab, 'people').click();
    await cell(tab, 'Zoë').waitFor();
    await show(tab, 'both.RData', valid('container-v3-xdr-gzip.RData'));
    expect(await line(tab, 'people').getAttribute('aria-selected')).toBe('true');
    await show(tab, 'both.RData', valid('data-frame.rds'));
    await cell(tab, 'Ana').waitFor();
    expect(await tab.getByRole('tree').count()).toBe(0);
    await tab.close();
  });

  test.concurrent('a file that changes keeps what was closed', async ({ expect }) => {
    const tab = await open('lists.RData', lists({ a: 2, b: 2 }));
    await line(tab, 'b').click();
    await tab.getByRole('treeitem', { name: '[[2]]' }).click();
    await line(tab, 'b').press('ArrowLeft');
    await show(tab, 'lists.RData', lists({ a: 2, b: 3 }));
    expect(await place(tab)).toMatch(/^b\s*\[\[2\]\]/);
    expect(await line(tab, 'b').getAttribute('aria-expanded')).toBe('false');

    // Even the only object, which is open at first.
    await show(tab, 'list.rds', rds(list({ x: numbers(1), y: numbers(1) })));
    await line(tab, 'y').click();
    await line(tab, 'list').press('ArrowLeft');
    await show(tab, 'list.rds', rds(list({ x: numbers(1), y: numbers(2) })));
    await expect.poll(() => status(tab)).toContain('2 values');
    expect(await line(tab, 'list').getAttribute('aria-expanded')).toBe('false');
    await tab.close();
  });

  test.concurrent('a file that changes keeps what was open', async ({ expect }) => {
    const tab = await open('lists.RData', lists({ a: 2, b: 2, c: 2 }));
    await line(tab, 'c').click();
    await line(tab, 'c').press('ArrowRight');
    await expect.poll(() => tab.getByRole('treeitem').count()).toBe(5);
    await show(tab, 'lists.RData', lists({ b: 2, c: 2 }));
    await expect.poll(() => line(tab, 'c').getAttribute('aria-expanded')).toBe('true');
    expect(await line(tab, 'b').getAttribute('aria-expanded')).toBe('false');

    const more = tab.locator('.list').getByRole('button', { name: 'Show more' });
    await show(tab, 'long.RData', lists({ long: 1000 }));
    expect(await more.count()).toBe(0);
    await show(tab, 'long.RData', lists({ long: 3000 }));
    await more.click();
    await tab.locator('.list').getByRole('button', { name: '[[1500]]' }).click();
    await cell(tab, '1500').waitFor();
    await show(tab, 'long.RData', lists({ long: 3000 }));
    expect(await place(tab)).toMatch(/^long\s*\[\[1500\]\]/);
    await tab.close();
  });

  test.concurrent('a table that stays open shows what a new version has in it', async ({
    expect,
  }) => {
    const tab = await open('people.RData', rdata({ people: named(2, 'x') }));
    const people = frame(2, ['x', numbers(2)], ['inside', named(2, 'y')]);
    await show(tab, 'people.RData', rdata({ people, other: numbers(2) }));
    const names = () => tab.locator('.tree-name').allInnerTexts();
    await expect.poll(names).toEqual(['people', 'inside', 'other']);
    await tab.close();
  });

  test.concurrent('a column without a line any more gives way to its table', async ({ expect }) => {
    const matrix = [525, 2, 1, 2, ...attribute('dim', [13, 2, 2, 1]), 254];
    const version = (x: Lines) => rdata({ first: numbers(2), table: frame(2, ['x', x]) });
    const tab = await open('scaled.RData', version(matrix));
    await line(tab, 'table').click();
    await line(tab, 'table').press('ArrowRight');
    await line(tab, 'x').click();
    await expect.poll(() => place(tab)).toMatch(/^table\s*x/);
    await show(tab, 'scaled.RData', version(numbers(2)));
    await expect.poll(() => place(tab)).toMatch(/^table/);
    expect(await line(tab, 'table').getAttribute('aria-selected')).toBe('true');
    await tab.close();
  });

  test.concurrent('the tree does not hide a new version without one', async () => {
    const tab = await open('both.RData', valid('container-v3-xdr-gzip.RData'));
    await tab.setViewportSize({ width: 400, height: 500 });
    await tab.getByRole('button', { name: 'Objects' }).click();
    await show(tab, 'both.RData', valid('data-frame.rds'));
    await cell(tab, 'Ana').waitFor();
    await tab.close();
  });

  test.concurrent('a file that changes too often is shown all the same', async ({ expect }) => {
    const tab = await openPage();
    await tab.evaluate(() => page.slow());
    /** Without waiting for it. */
    const save = (rows: number, size: number) =>
      tab.evaluate(([wasm, file, size]) => void page.show(wasm, 'a.rds', file, size), [
        wasm,
        longTable(rows),
        size,
      ] as const);
    const finish = () => tab.evaluate(() => page.finish());

    await save(10, 412_000_000);
    await tab.getByRole('heading', { name: 'Reading the file' }).waitFor();
    expect(await tab.locator('.message').innerText()).toContain('412 MB');
    await save(20, 2_000);
    await save(30, 3_000);
    // One at a time: what has started is shown, then the last one.
    expect(await finish()).toBe(1);
    await expect.poll(() => status(tab)).toMatch(/^10 rows.*412 MB$/s);
    await expect.poll(finish).toBe(1);
    await expect.poll(() => status(tab)).toMatch(/^30 rows.*3.0 kB$/s);
    expect(await tab.evaluate(() => page.calls)).toEqual(['read', 'read']);
    // The old one may take a moment to go.
    await expect.poll(() => tab.workers().length).toBe(1);
    await tab.close();
  });

  test.concurrent('the colours are those of the system, or of VS Code', async ({ expect }) => {
    const tab = await open('people.rds', valid('data-frame.rds'));
    const background = () => tab.evaluate(() => getComputedStyle(document.body).backgroundColor);
    await tab.emulateMedia({ colorScheme: 'light' });
    expect(await background()).toBe('rgb(255, 255, 255)');
    await tab.emulateMedia({ colorScheme: 'dark' });
    expect(await background()).toBe('rgb(31, 31, 31)');
    await tab.evaluate(() => {
      document.documentElement.style.setProperty('--vscode-editor-background', '#012345');
    });
    expect(await background()).toBe('rgb(1, 35, 69)');
    await tab.close();
  });
}
