import type { Page } from 'playwright-core';
import { beforeAll, describe, test } from 'vitest';
import { fixture, longTable, valid } from '../../engine/tests/files';
import type { BrowserName } from '../../engine/tests/hosts';
import { buildPage } from './browsers';
import { lists, show } from './file';
import { findProblems, findSelected, SIZES } from './look';

const FILES = {
  objects: valid('container-v3-xdr-gzip.RData'),
  table: longTable(5_000),
  list: valid('container-v3-xdr-gzip.rds'),
  notice: valid('strings-latin1-session-v2.rds'),
  message: fixture('hostile/truncated-gzip.rds'),
};

/** The viewer in editors of every size, on these kinds of screens. */
export function testSizes(name: BrowserName, ratios: number[]): void {
  let openPage: Awaited<ReturnType<typeof buildPage>>;
  beforeAll(async () => {
    openPage = await buildPage(name, 'file.page.ts');
  });

  async function open(file: keyof typeof FILES, ratio?: number): Promise<Page> {
    const tab = await openPage({ ratio });
    await show(tab, 'file.rds', FILES[file]);
    return tab;
  }

  /** Two images later, the page has its new size. */
  async function resize(tab: Page, size: { width: number; height: number }): Promise<void> {
    await tab.setViewportSize(size);
    await tab.evaluate(
      () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))
    );
  }

  describe.each(ratios)('pixel ratio %s', (ratio) => {
    test.concurrent('nothing is cut, overlaps or is out of reach', async ({ expect }) => {
      for (const file of Object.keys(FILES) as (keyof typeof FILES)[]) {
        const tab = await open(file, ratio);
        if (file === 'objects') {
          await tab.getByRole('treeitem', { name: 'people' }).click();
          await tab.getByRole('gridcell', { name: 'Zoë' }).click();
          await tab.locator('.status', { hasText: 'name[2] Zoë' }).waitFor();
        }
        for (const size of SIZES) {
          await resize(tab, size);
          const where = `${file} at ${size.width} × ${size.height}`;
          expect(await tab.evaluate(findProblems), where).toEqual([]);
          if (file !== 'table') continue;
          await tab.focus('[role=grid]');
          await tab.keyboard.press('Control+End');
          await expect.poll(() => tab.evaluate(findSelected), { message: where }).toBe('whole');
        }
        await tab.close();
      }
    });

    test.concurrent('a new size keeps the place on the screen', async ({ expect }) => {
      const tab = await open('table', ratio);
      const firstRow = () =>
        tab.locator('.grid-body .grid-row').first().getAttribute('aria-rowindex');
      await tab.mouse.move(150, 150);
      await tab.mouse.wheel(0, 24 * 1000);
      await expect.poll(firstRow).toBe('1002');
      for (const size of SIZES) {
        await resize(tab, size);
        expect(await firstRow()).toBe('1002');
      }
      await tab.close();
    });
  });

  test.concurrent('a narrow editor shows the tree when it is asked for', async ({ expect }) => {
    const tab = await open('objects');
    const tree = tab.getByRole('tree');
    const button = tab.getByRole('button', { name: 'Objects' });
    await tree.waitFor();
    expect(await button.isVisible()).toBe(false);

    await resize(tab, { width: 300, height: 200 });
    expect(await tree.isVisible()).toBe(false);
    await button.click();
    await tab.getByRole('treeitem', { name: 'numbers', selected: true }).waitFor();
    expect(await tab.evaluate(findProblems)).toEqual([]);
    await tab.keyboard.press('ArrowDown');
    await tab.keyboard.press('Enter');
    await tab.getByRole('gridcell', { name: 'Zoë' }).waitFor();
    expect(await tree.isVisible()).toBe(false);

    // To open or close an element is not to choose it.
    await show(tab, 'lists.RData', lists({ a: 2, b: 2 }));
    await button.click();
    await tab.keyboard.press('ArrowDown');
    await tab.keyboard.press('ArrowRight');
    await expect.poll(() => tab.getByRole('treeitem').count()).toBe(4);
    await tab.getByRole('treeitem', { name: 'a', selected: true }).waitFor();
    await tab.keyboard.press('ArrowLeft');
    await expect.poll(() => tab.getByRole('treeitem').count()).toBe(2);
    await tab.keyboard.press('Escape');
    await tab.keyboard.press('Enter');
    await tree.waitFor();
    await tab.keyboard.press('Escape');
    expect(await tree.isVisible()).toBe(false);
    expect(await button.evaluate((button) => button === document.activeElement)).toBe(true);
    await tab.close();
  });

  test.concurrent('Windows high contrast shows what is selected', async ({ expect }) => {
    const tab = await open('objects');
    await tab.emulateMedia({ forcedColors: 'active' });
    await tab.getByRole('treeitem', { name: 'people' }).click();
    await tab.getByRole('gridcell', { name: 'Zoë' }).click();
    const line = (selector: string) =>
      tab.locator(selector).evaluate((element) => {
        const { outlineStyle, outlineColor, backgroundColor } = getComputedStyle(element);
        return outlineStyle === 'solid' && outlineColor !== backgroundColor;
      });
    await tab.locator('.grid-cell[aria-selected=true]').waitFor();
    expect(await line('.grid-cell[aria-selected=true]')).toBe(true);
    expect(await line('.tree-line[aria-selected=true]')).toBe(true);
    await tab.getByRole('columnheader', { name: /^age / }).getByRole('button').click();
    await tab.getByRole('button', { name: 'Ascending', exact: true }).click();
    await tab.locator('dialog [aria-pressed=true]').waitFor();
    expect(await line('dialog [aria-pressed=true]')).toBe(true);
    await tab.close();
  });
}
