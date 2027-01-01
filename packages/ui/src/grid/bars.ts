import type { Sheet } from './sheet';
import type { Track } from './track';

/** A browser still scrolls for some time after the last move of the wheel. */
const WHEEL = 500;
/** Without a move for this long, it has stopped. Firefox does not always send `scrollend`. */
const REST = 200;

/** Tells the sheet when the user scrolls. */
export function followBars(grid: HTMLElement, sheet: Sheet): () => void {
  let wheel = Number.NEGATIVE_INFINITY;
  let rest: ReturnType<typeof setTimeout> | undefined;
  const events = new AbortController();
  const listen = (type: string, listener: () => void) =>
    grid.addEventListener(type, listener, { passive: true, signal: events.signal });

  listen('wheel', () => {
    wheel = performance.now();
  });
  // It may be on a scrollbar.
  listen('pointerdown', () => {
    wheel = Number.NEGATIVE_INFINITY;
  });
  listen('scroll', () => {
    // The sheet is about to put the scrollbars somewhere else.
    if (sheet.rows.isBarLate || sheet.columns.isBarLate) return;
    sheet.scroll(grid.scrollLeft, grid.scrollTop, performance.now() - wheel < WHEEL);
    putBars(grid, sheet);
    clearTimeout(rest);
    rest = setTimeout(settle, REST);
  });
  function settle() {
    sheet.rows.settle();
    sheet.columns.settle();
    putBars(grid, sheet);
  }
  return () => events.abort();
}

/** Puts the scrollbars where the sheet wants them. */
export function putBars(grid: HTMLElement, { rows, columns }: Sheet): void {
  putBar(grid, 'scrollTop', rows);
  putBar(grid, 'scrollLeft', columns);
}

function putBar(grid: HTMLElement, side: 'scrollTop' | 'scrollLeft', track: Track): void {
  if (!track.isBarLate) return;
  grid[side] = track.bar;
  // The browser may round it.
  track.bar = grid[side];
  track.isBarLate = false;
}
