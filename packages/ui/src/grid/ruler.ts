import type { RefObject } from 'preact';
import type { Ruler } from './sheet';

/** Spaces on both sides of a cell, and its line. */
const AROUND = 21;
const BETWEEN = 8;
/** The arrow, even when the column is not sorted, and the button of the menu. */
const MARKS = 14 + (matchMedia('(pointer: coarse)').matches ? 42 : 19);

/** Measures texts as this grid shows them. */
export function rulerOf(grid: RefObject<HTMLElement | null>): Ruler {
  const context = document.createElement('canvas').getContext('2d');
  const measure = (text: string) => context?.measureText(text).width ?? 0;
  const use = (part: 'header' | 'body') => {
    const element = grid.current?.querySelector(`.grid-${part}`);
    if (context && element) context.font = getComputedStyle(element).font;
  };
  return {
    cells(texts) {
      use('body');
      return Math.ceil(Math.max(0, ...texts.map(measure))) + AROUND;
    },
    header({ name, type }) {
      use('body');
      const side = BETWEEN + measure(type.text);
      use('header');
      return Math.ceil(measure(name.text) + side) + MARKS + AROUND;
    },
  };
}
