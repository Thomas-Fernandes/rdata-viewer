import type { Page } from 'playwright-core';
import { beforeAll, describe, expect, test } from 'vitest';
import type { BrowserName } from '../../engine/tests/hosts';
import { buildPage } from './browsers';
import type { GridPage, Options } from './grid.page';

declare const page: GridPage;

const LONG: Options = { rows: 10_000_000, columns: 2_000 };
const LAST = LONG.rows - 1;
/** The height of the headers. */
const HEADER = 28;

const settle = (tab: Page) => tab.evaluate(() => page.settled());
const visible = (tab: Page) => tab.evaluate(() => page.visible());
const selected = (tab: Page) => tab.evaluate(() => page.seen.selected);

/** Does something that scrolls, and waits for its end. */
async function scroll(tab: Page, move: () => Promise<void>): Promise<void> {
  const before = await tab.evaluate(() => page.seen.scrolls);
  await move();
  await tab.waitForFunction((before) => page.seen.scrolls > before, before);
  await settle(tab);
}

/** Repeats a move, and fails when it skips a row, goes back or stays there. */
async function expectNoneSkipped(tab: Page, times: number, move: () => Promise<void>) {
  let before = await visible(tab);
  for (let i = 0; i < times; i++) {
    await scroll(tab, move);
    const after = await visible(tab);
    expect(after.first).toBeGreaterThan(before.first);
    expect(after.first).toBeLessThanOrEqual(before.last + 1);
    before = after;
  }
}

/** Drags the vertical scrollbar to a part of its length. */
async function dragBar(tab: Page, share: number): Promise<void> {
  const grid = tab.locator('[role=grid]');
  const now = await grid.evaluate((grid) => grid.scrollTop / grid.scrollHeight);
  const steps = Array.from({ length: 20 }, (_, i) => now + ((share - now) * (i + 1)) / 20);
  await scroll(tab, async () => {
    if (tab.context().browser()?.browserType().name() === 'firefox') {
      // Playwright hides its scrollbars. The wheel must have stopped.
      await tab.waitForTimeout(500);
      for (const step of steps) {
        await grid.evaluate((grid, step) => grid.scrollTo(0, step * grid.scrollHeight), step);
      }
    } else {
      // There is a button at both ends.
      const at = (share: number) => 24 + 652 * share;
      await tab.mouse.move(1194, at(now));
      await tab.mouse.down();
      for (const step of steps) await tab.mouse.move(1194, at(step));
      await tab.mouse.up();
    }
  });
}

/** What the grid does in every browser. */
export function testGrid(name: BrowserName): void {
  let openPage: Awaited<ReturnType<typeof buildPage>>;
  beforeAll(async () => {
    openPage = await buildPage(name, 'grid.page.tsx');
  });

  async function open(options: Options, scale?: number): Promise<Page> {
    const tab = await openPage({ scale });
    await tab.evaluate((options) => page.start(options), options);
    await settle(tab);
    await tab.mouse.move(600, 300);
    return tab;
  }

  /** No cell was ever somewhere else. Empty ones are counted in frames. */
  async function expectRight(tab: Page, mostEmpty = 0, questions = 1): Promise<void> {
    const seen = await tab.evaluate(() => page.seen);
    expect(seen.wrong).toBe(0);
    expect(seen.questions).toBeLessThanOrEqual(questions);
    // Before the first answer, there is nothing to show.
    expect(seen.empty).toBeLessThanOrEqual(mostEmpty + 12);
  }

  describe.each([1, 1.25, 2])('scale %s', (scale) => {
    test.concurrent('every row of 10 million can be reached', async ({ expect }) => {
      const tab = await open(LONG, scale);
      await expectNoneSkipped(tab, 8, () => tab.mouse.wheel(0, 120));

      await dragBar(tab, 0.5);
      const middle = await visible(tab);
      expect(middle.first).toBeGreaterThan(3_000_000);
      expect(middle.first).toBeLessThan(7_000_000);
      await tab.mouse.move(600, 300);
      await expectNoneSkipped(tab, 8, () => tab.mouse.wheel(0, 120));

      await tab.focus('[role=grid]');
      await scroll(tab, () => tab.keyboard.press('Control+Home'));
      expect((await visible(tab)).first).toBe(0);
      await expectNoneSkipped(tab, 8, () => tab.keyboard.press('PageDown'));

      await dragBar(tab, 1.2);
      expect((await visible(tab)).last).toBe(LAST);
      await scroll(tab, () => tab.keyboard.press('Control+End'));
      await tab.keyboard.press('ArrowUp');
      await settle(tab);
      expect((await visible(tab)).last).toBe(LAST);
      expect(await selected(tab)).toBe(`${LAST - 1}:1999`);
      await expectRight(tab);
      await tab.close();
    });
  });

  test.concurrent('the first rows are asked for at once, and only once', async ({ expect }) => {
    const tab = await openPage();
    const reads = await tab.evaluate((options) => {
      page.start(options);
      return page.seen.reads;
    }, LONG);
    await settle(tab);
    expect([reads, await tab.evaluate(() => page.seen.reads)]).toEqual([1, 1]);
    await tab.close();
  });

  test.concurrent('a page that is not displayed keeps the place of its table', async ({
    expect,
  }) => {
    const tab = await openPage();
    const display = (value: string) =>
      tab.evaluate((value) => {
        document.documentElement.style.display = value;
        // Two images later, the observer has seen it.
        return new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      }, value);
    await display('none');
    await tab.evaluate((options) => page.start(options), LONG);
    await display('block');
    await settle(tab);
    expect(await visible(tab)).toMatchObject({ first: 0 });

    await tab.focus('[role=grid]');
    await scroll(tab, () => tab.keyboard.press('PageDown'));
    const before = await visible(tab);
    await display('none');
    await display('block');
    await settle(tab);
    expect(await visible(tab)).toEqual(before);
    await tab.close();
  });

  test.concurrent('the last column stays on the screen with its real width', async ({ expect }) => {
    const tab = await open({ rows: 100, columns: 100, hasLongNames: true });
    await tab.focus('[role=grid]');
    await scroll(tab, () => tab.keyboard.press('End'));
    const box = await tab.locator('[aria-selected=true]').boundingBox();
    expect(box?.width).toBeGreaterThan(150);
    expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(1200);
    await tab.close();
  });

  test.concurrent('a trackpad moves the table by as much as the fingers', async ({ expect }) => {
    const tab = await open(LONG);
    for (let i = 0; i < 100; i++) await tab.mouse.wheel(0, i % 2 ? 3 : 5);
    await expect.poll(() => tab.evaluate(() => page.top())).toBeCloseTo(400, -1);
    // And a wheel, even by more than the screen.
    await dragBar(tab, 0.5);
    await tab.mouse.move(600, 300);
    const before = await tab.evaluate(() => page.top());
    await scroll(tab, () => tab.mouse.wheel(0, 2_000));
    expect((await tab.evaluate(() => page.top())) - before).toBeCloseTo(2_000, -1);
    await expectRight(tab);
    await tab.close();
  });

  test.concurrent.each([0.694, 1, 1.25, 1.5, 2, 2.074])('lines are sharp at %s', async (scale) => {
    const tab = await open({ rows: 500, columns: 50 }, scale);
    await scroll(tab, () => tab.mouse.wheel(333, 77));
    // The row under the mouse has another colour.
    await tab.mouse.move(600, 10);
    const box = await tab
      .locator('.grid-body .grid-row')
      .nth(12)
      .locator('.grid-cell')
      .nth(5)
      .boundingBox();
    const [x, y] = [box?.x ?? 0, box?.y ?? 0].map((side) => Math.round(side * scale)) as [
      number,
      number,
    ];
    const image = (await tab.screenshot()).toString('base64');
    // Where there is no text: the edge of a cell, and the top of a row.
    for (const strip of [
      [x + 4, y - 150, 1, 300],
      [x - 150, y + 3, 300, 1],
    ] as const) {
      const colours = await tab.evaluate(([image, strip]) => page.coloursOf(image, [...strip]), [
        image,
        strip,
      ] as const);
      expect(colours.length, colours.join(' ')).toBe(2);
    }
    await tab.close();
  });

  test.concurrent('a table stays at its end when the room changes', async ({ expect }) => {
    const tab = await open({ rows: 500, columns: 3, hasLabels: true });
    await tab.focus('[role=grid]');
    await tab.keyboard.press('Control+End');
    for (const height of [300, 700, 200]) {
      await tab.setViewportSize({ width: 1200, height });
      await expect.poll(() => visible(tab)).toMatchObject({ last: 499 });
    }
    // Two sizes before the next image.
    await tab.evaluate(async () => {
      const resize = (height: string) => {
        document.body.style.height = height;
        return document.querySelector('.grid')?.scrollTop;
      };
      resize('400px');
      await new Promise(requestAnimationFrame);
      resize('700px');
      resize('200px');
      // The browser says later that it has moved the scrollbar.
      await new Promise((resolve) => setTimeout(resolve, 200));
    });
    expect(await visible(tab)).toMatchObject({ last: 499 });
    await tab.close();
  });

  test.concurrent('a click selects the cell that is there, even an old one', async ({ expect }) => {
    const tab = await open(LONG);
    await tab.evaluate(() => page.stop());
    const clicked = await tab.evaluate(async () => {
      const grid = document.querySelector('[role=grid]');
      grid?.scrollTo(0, 5_000);
      await new Promise((resolve) => grid?.addEventListener('scroll', resolve, { once: true }));
      // The rows that are wanted have not come yet.
      const cell = document.querySelectorAll('.grid-cell')[12];
      const { x = 0, y = 0 } = cell?.getBoundingClientRect() ?? {};
      const at = { clientX: x + 5, clientY: y + 5 };
      cell?.dispatchEvent(new MouseEvent('click', { bubbles: true, ...at }));
      return cell?.textContent;
    });
    expect(clicked).toMatch(/^\d+:\d+$/);
    expect(await selected(tab)).toBe(clicked);
    await tab.close();
  });

  test.concurrent('the scrollbar cannot cancel a key that is not drawn yet', async ({ expect }) => {
    const tab = await open({ rows: 500, columns: 3 });
    await tab.evaluate(() => {
      const grid = document.querySelector('[role=grid]');
      grid?.dispatchEvent(new KeyboardEvent('keydown', { key: 'End', ctrlKey: true }));
      grid?.dispatchEvent(new Event('scroll'));
    });
    await expect.poll(() => visible(tab)).toMatchObject({ last: 499 });
    await tab.close();
  });

  test.concurrent('rows follow the size of the font', async ({ expect }) => {
    const tab = await open({ rows: 5000, columns: 3 });
    await scroll(tab, () => tab.mouse.wheel(0, 24_000));
    expect((await visible(tab)).first).toBe(1000);
    await tab.evaluate(() => document.body.style.setProperty('--cell-size', '20px'));
    await expect.poll(() => visible(tab)).toEqual({ first: 1000, last: 1015 });
    await expect
      .poll(async () => {
        await tab.mouse.click(100, HEADER + 40 * 3 + 20);
        return selected(tab);
      })
      .toMatch(/^1003:/);
    // Another version of the table comes back to the same place.
    await tab.evaluate(() => page.start({ rows: 6000, columns: 3 }));
    await expect.poll(() => visible(tab)).toEqual({ first: 1000, last: 1015 });
    await tab.close();
  });

  test.concurrent('each arrow goes to the next row, and the row stays visible', async ({
    expect,
  }) => {
    const tab = await open(LONG);
    await tab.mouse.click(600, HEADER + 24 * 20 + 12);
    for (let row = 21; row < 60; row++) {
      await tab.keyboard.press('ArrowDown');
      expect(await selected(tab)).toMatch(new RegExp(`^${row}:`));
    }
    await expect.poll(() => visible(tab)).toMatchObject({ last: 59 });
    // A page further, the cell is at the same place on the screen.
    await tab.keyboard.press('ArrowUp');
    await tab.keyboard.press('PageDown');
    const row = Number.parseInt(await selected(tab), 10);
    expect(row).toBeGreaterThan(80);
    await expect.poll(() => visible(tab)).toMatchObject({ last: row + 1 });
    await expectRight(tab);
    await tab.close();
  });

  test.concurrent('slow answers never show a wrong row', async ({ expect }) => {
    const tab = await open({ ...LONG, slow: 120 });
    await settle(tab);
    for (let i = 0; i < 15; i++) {
      await tab.mouse.wheel(i % 3 === 0 ? 700 : 0, 900);
      await tab.waitForTimeout(40);
    }
    await dragBar(tab, 0.7);
    await dragBar(tab, 0.2);
    const { first, last } = await visible(tab);
    expect(last - first).toBeGreaterThan(20);
    await expectRight(tab, 200);
    await tab.close();
  });

  test.concurrent('an answer that is late leaves the cells empty, at the right place', async ({
    expect,
  }) => {
    const tab = await open({ ...LONG, slow: 0 });
    await tab.evaluate(() => page.stop());
    await tab.focus('[role=grid]');
    await tab.keyboard.press('Control+End');
    await expect.poll(() => visible(tab)).toMatchObject({ last: LAST });
    expect(await tab.locator('.grid-cell').allTextContents()).not.toContain(/./);
    // Nothing moves when the names of the columns come.
    await tab.evaluate(() => page.start({ rows: 5, columns: 3 }));
    expect((await tab.locator('.grid-header').boundingBox())?.height).toBe(HEADER);
    await tab.close();
  });

  test.concurrent('a width stays when the grid scrolls', async ({ expect }) => {
    const tab = await open(LONG);
    const second = tab.getByRole('columnheader', { name: /^column 1 *int/ });
    const widthOf = async () => Math.round((await second.boundingBox())?.width ?? 0);
    const before = await widthOf();
    const { x = 0, width = 0 } = (await second.boundingBox()) ?? {};
    await tab.mouse.move(x + width - 3, 10);
    await tab.mouse.down();
    await tab.mouse.move(x + width + 47, 10, { steps: 5 });
    await tab.mouse.up();
    expect(await widthOf()).toBe(before + 50);

    await tab.mouse.move(600, 300);
    await scroll(tab, () => tab.mouse.wheel(50_000, 50_000));
    expect(await second.count()).toBe(0);
    await tab.focus('[role=grid]');
    await scroll(tab, () => tab.keyboard.press('Control+Home'));
    expect(await widthOf()).toBe(before + 50);
    await expectRight(tab);
    await tab.close();
  });

  /** The first header sorts: what it says, and the rows on the screen. */
  const sorted = (tab: Page) =>
    tab.evaluate(() => [
      document.querySelector('.grid-head')?.getAttribute('aria-sort') ?? null,
      page.seen.sorts,
      document.querySelector('.grid-cell')?.textContent,
    ]);

  test.concurrent('a click on a header sorts, but not on its edge', async ({ expect }) => {
    const tab = await open({ rows: 500, columns: 8 });
    const head = tab.locator('.grid-head').first();
    const { x = 0, width = 0 } = (await head.boundingBox()) ?? {};
    const edge = x + width - 3;
    await tab.mouse.click(edge, 10);
    await tab.mouse.move(edge, 10);
    await tab.mouse.down();
    // It ends on the name of the same column.
    await tab.mouse.move(x + 20, 10, { steps: 5 });
    await tab.mouse.up();
    expect((await head.boundingBox())?.width).toBeLessThan(width);
    expect(await sorted(tab)).toEqual([null, 0, '0:0']);

    await head.click({ position: { x: 12, y: 10 } });
    await expect.poll(() => sorted(tab)).toEqual(['ascending', 1, '0:0']);
    await head.click({ position: { x: 12, y: 10 } });
    await expect.poll(() => sorted(tab)).toEqual(['descending', 2, '499:0']);
    // A list cannot be sorted.
    await tab.locator('.grid-head').nth(2).click();
    expect(await sorted(tab)).toEqual(['descending', 2, '499:0']);
    await expectRight(tab);
    await tab.close();
  });

  test.concurrent('the old rows stay until the sorted ones come, and the cell follows', async ({
    expect,
  }) => {
    const tab = await open({ ...LONG, slow: 300 });
    await scroll(tab, () => tab.mouse.wheel(0, 2400));
    await settle(tab);
    await tab.mouse.click(600, HEADER + 24 * 5 + 12);
    const before = await selected(tab);
    const { empty } = await tab.evaluate(() => page.seen);
    for (const order of ['ascending', 'descending', 'ascending']) {
      await tab.evaluate(() => {
        document.querySelector<HTMLElement>('.grid-head')?.click();
        // This row is about to go: nobody can tell which one was meant.
        document.querySelector<HTMLElement>('.grid-cell')?.click();
      });
      await expect.poll(async () => (await sorted(tab))[0]).toBe(order);
    }
    expect((await visible(tab)).first).toBe(0);
    expect(await selected(tab)).toBe(before);
    expect((await tab.evaluate(() => page.seen)).empty).toBe(empty);
    await tab.keyboard.press('ArrowDown');
    await settle(tab);
    expect(await selected(tab)).toBe(before.replace(/^\d+/, (row) => `${Number(row) + 1}`));
    // The old rows may still be asked for.
    await expectRight(tab, empty + 40, 2);
    await tab.close();
  });

  test.concurrent('a click always selects the row that is on the screen', async ({ expect }) => {
    const tab = await open({ ...LONG, slow: 90 });
    /** Sorts, goes far sideways, and clicks until a cell is selected. */
    const clickWhileTurning = (left: number) =>
      tab.evaluate(async (left) => {
        document.querySelector<HTMLElement>('.grid-head')?.click();
        document.querySelector('[role=grid]')?.scrollTo(left, 0);
        page.seen.selected = '';
        let clicked: string | null | undefined;
        while (!page.seen.selected) {
          await new Promise(requestAnimationFrame);
          const cell = document.querySelector<HTMLElement>('.grid-row:nth-child(4) .grid-cell');
          clicked = cell?.textContent;
          cell?.click();
        }
        await page.settled();
        return [clicked, document.querySelector('.grid-cell[aria-selected=true]')?.textContent];
      }, left);
    for (let i = 0; i < 4; i++) {
      await tab.locator('.grid-head').first().click();
      await settle(tab);
      for (const left of [4000, 0]) {
        const [clicked, selected] = await clickWhileTurning(left);
        expect(selected).toBe(clicked);
      }
    }
    await tab.close();
  });

  test.concurrent('the keys do not move the order that is coming', async ({ expect }) => {
    const tab = await open({ rows: 500, columns: 8 });
    await tab.focus('[role=grid]');
    await tab.keyboard.press('ArrowDown');
    await tab.evaluate(() => {
      document.querySelector<HTMLElement>('.grid-head')?.click();
      const down = new KeyboardEvent('keydown', { key: 'PageDown', bubbles: true });
      for (let i = 0; i < 3; i++) document.activeElement?.dispatchEvent(down);
    });
    await tab.evaluate(() => page.settled());
    await expect.poll(async () => (await sorted(tab))[0]).toBe('ascending');
    expect((await visible(tab)).first).toBe(0);
    await tab.close();
  });

  test.concurrent('what has the keys keeps its colour under the mouse', async ({ expect }) => {
    const tab = await open({ rows: 500, columns: 8 });
    const colourOf = (selector: string) =>
      tab.locator(selector).evaluate((element) => getComputedStyle(element).backgroundColor);
    for (const [selector, key] of [
      ['.grid-cell[aria-selected=true]', 'ArrowDown'],
      ['.grid-head.is-active', 'ArrowUp'],
    ] as const) {
      await tab.mouse.move(0, 0);
      await tab.focus('[role=grid]');
      await tab.keyboard.press(key);
      await tab.locator(selector).waitFor();
      const colour = await colourOf(selector);
      await tab.locator(selector).hover();
      expect(await colourOf(selector)).toBe(colour);
    }
    await tab.close();
  });

  test.concurrent('the button of a menu stays in the narrowest column', async ({ expect }) => {
    const tab = await open({ rows: 500, columns: 8 });
    const head = tab.locator('.grid-head').first();
    await head.click({ position: { x: 12, y: 10 } });
    await tab.locator('[aria-sort]').waitFor();
    const { x = 0, width = 0 } = (await head.boundingBox()) ?? {};
    await tab.mouse.move(x + width - 3, 10);
    await tab.mouse.down();
    await tab.mouse.move(x, 10, { steps: 5 });
    await tab.mouse.up();
    const box = await head.boundingBox();
    const button = await head.locator('button').boundingBox();
    expect(button?.x).toBeGreaterThan(x);
    expect((button?.x ?? 0) + (button?.width ?? 0)).toBeLessThan(x + (box?.width ?? 0));
    await tab.close();
  });

  test.concurrent('the keys sort too', async ({ expect }) => {
    const tab = await open({ rows: 500, columns: 40 });
    await tab.focus('[role=grid]');
    const active = () =>
      tab.evaluate(() => {
        const id = document.activeElement?.getAttribute('aria-activedescendant');
        const element = id && document.getElementById(id);
        return element ? `${element.getAttribute('role')} ${element.textContent}` : '';
      });
    for (const key of ['ArrowDown', 'ArrowUp', 'Enter', 'Enter']) await tab.keyboard.press(key);
    await expect.poll(() => sorted(tab)).toEqual(['descending', 2, '499:0']);
    expect(await active()).toMatch(/^columnheader column 0/);
    await tab.keyboard.press('ArrowDown');
    expect(await selected(tab)).toBe('499:0');
    expect(await active()).toBe('gridcell 499:0');
    for (const key of ['ArrowUp', 'End']) await tab.keyboard.press(key);
    await expect.poll(active).toMatch(/^columnheader column 39/);
    await expectRight(tab, 0, 2);
    await tab.close();
  });

  // Playwright moves a finger in Chromium only.
  test.runIf(name === 'chromium')('a finger sorts, resizes and scrolls', async () => {
    const tab = await openPage({ hasTouch: true });
    await tab.evaluate((options) => page.start(options), { rows: 500, columns: 40 });
    await settle(tab);
    const head = tab.locator('.grid-head').first();
    const { x = 0, width = 0 } = (await head.boundingBox()) ?? {};
    const devTools = await tab.context().newCDPSession(tab);
    async function swipe(from: number, to: number) {
      const touch = (type: 'touchStart' | 'touchMove' | 'touchEnd', x?: number) =>
        devTools.send('Input.dispatchTouchEvent', { type, touchPoints: x ? [{ x, y: 12 }] : [] });
      await touch('touchStart', from);
      for (let i = 1; i <= 10; i++) await touch('touchMove', from + ((to - from) * i) / 10);
      await touch('touchEnd');
    }
    await swipe(x + width - 20, x + width + 30);
    expect((await head.boundingBox())?.width).toBe(width + 50);
    // From a name: the widths are not the same with all the fonts.
    const { x: sixth = 0 } = (await tab.locator('.grid-head').nth(5).boundingBox()) ?? {};
    await scroll(tab, () => swipe(sixth + 12, sixth - 288));
    expect(await tab.locator('[role=grid]').evaluate((grid) => grid.scrollLeft)).toBeGreaterThan(
      200
    );
    expect(await tab.evaluate(() => page.seen.sorts)).toBe(0);
    await tab
      .locator('.grid-head')
      .nth(3)
      .tap({ position: { x: 12, y: 10 } });
    await expect.poll(() => tab.evaluate(() => page.seen.sorts)).toBe(1);
    await tab.locator('.title-menu').nth(3).tap();
    await expect.poll(() => tab.evaluate(() => page.seen.menus)).toBe(1);
    expect(await tab.evaluate(() => page.seen.sorts)).toBe(1);
    await tab.close();
  });
}
