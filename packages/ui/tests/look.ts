import type { Frame, Page } from 'playwright-core';

export const cell = (viewer: Page | Frame, text: string) =>
  viewer.getByRole('gridcell', { name: text, exact: true });
export const status = (viewer: Page | Frame) => viewer.locator('.status').innerText();

/** Sizes of an editor: one of three side by side, above a terminal, on a wide screen. */
export const SIZES = [300, 600, 800, 1000, 1900, 3800].flatMap((width) =>
  [200, 700].map((height) => ({ width, height }))
);

/** All that is not where it should be. */
export function findProblems(): string[] {
  const problems: string[] = [];
  const nameOf = (element: Element) => `${element.className || element.tagName}`;
  const boxOf = (element: Element) => element.getBoundingClientRect();
  const isIn = (inner: DOMRect, outer: DOMRect) =>
    inner.left > outer.left - 0.5 &&
    inner.right < outer.right + 0.5 &&
    inner.top > outer.top - 0.5 &&
    inner.bottom < outer.bottom + 0.5;

  const all = [...document.querySelectorAll('body *')].filter((element) =>
    element.checkVisibility()
  );
  // `innerWidth` is rounded.
  const screen = boxOf(document.documentElement);
  for (const element of all) {
    const isScrolled = element.parentElement?.closest('.grid, .tree, .list, .code');
    if (!isScrolled && !isIn(boxOf(element), screen))
      problems.push(`${nameOf(element)} is outside`);
  }
  for (const line of document.querySelectorAll('.path, .status, .notice, .tree-line, .title')) {
    const parts = [...line.children].filter((part) => part.checkVisibility()).map(boxOf);
    for (const [i, part] of parts.entries()) {
      const next = parts[i + 1];
      if (next && next.left < part.right - 0.5) problems.push(`${nameOf(line)} overlaps`);
    }
  }
  const texts =
    '.tree-name, .list-name, .list td:nth-child(-n + 3), .path > *, .status-main, .title-name';
  for (const text of document.querySelectorAll(texts)) {
    const isShort = (text.textContent ?? '').length <= 20;
    const isCut =
      text.scrollWidth > text.clientWidth && getComputedStyle(text).display !== 'inline';
    if (isShort && isCut) problems.push(`${nameOf(text)} cuts ${text.textContent}`);
  }
  const [first] = document.querySelectorAll('.grid-body .grid-row');
  for (const head of document.querySelectorAll('.grid-head')) {
    const column = head.getAttribute('aria-colindex');
    const cell = first?.querySelector(`[aria-colindex="${column}"]`);
    const isAligned =
      cell &&
      Math.abs(boxOf(cell).left - boxOf(head).left) < 0.1 &&
      Math.abs(boxOf(cell).right - boxOf(head).right) < 0.1;
    if (!isAligned) problems.push(`the header of column ${column} is not above it`);
  }
  return [...new Set(problems)];
}

/** What can be seen of the selected cell. */
export function findSelected() {
  const grid = document.querySelector('.grid');
  const body = document.querySelector('.grid-body')?.getBoundingClientRect();
  const cell = document.querySelector('.grid-cell[aria-selected=true]')?.getBoundingClientRect();
  if (!grid || !body || !cell) return 'not there';
  const { left, top } = grid.getBoundingClientRect();
  // A browser scrolls by whole pixels of the screen.
  const pixel = 1 / devicePixelRatio;
  const isWhole =
    cell.top > body.top - 0.5 &&
    cell.bottom < top + grid.clientHeight + pixel &&
    cell.right < left + grid.clientWidth + pixel;
  return isWhole ? 'whole' : 'cut';
}
