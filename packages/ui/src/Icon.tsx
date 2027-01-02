import type { Element } from '@rdata-viewer/engine';
import { isDataFrame } from './words';

const SHAPES = {
  table: 'M1.5 2.5h11v9h-11zM1.5 5.5h11M5.5 5.5v6',
  matrix: 'M1.5 2.5h11v9h-11zM1.5 5.5h11M1.5 8.5h11M5.2 2.5v9M8.8 2.5v9',
  vector: 'M4 2H2v10h2M10 2h2v10h-2M5.5 7h3',
  list: 'M1.5 3h2M1.5 7h2M1.5 11h2M6 3h6.5M6 7h6.5M6 11h6.5',
  nothing: 'M4 7h6',
  code: 'M9.5 2.5c-2-.6-2.8.4-3 2L5.4 11c-.3 1.3-1.2 1.5-2.2 1M4 6h5',
  opened: 'M3.5 5.5L7 9l3.5-3.5',
  closed: 'M5.5 3.5L9 7l-3.5 3.5',
  filter: 'M1.5 2.5h11L8.5 7.5v4l-3-1.5V7.5z',
  remove: 'M3.5 3.5l7 7M10.5 3.5l-7 7',
  warning: 'M7 1.8L12.8 12H1.2zM7 5.8v3M7 10.2v.7',
};
type Shape = keyof typeof SHAPES;

export function Icon({ shape }: { shape: Shape }) {
  return (
    <svg class={`icon is-${shape}`} viewBox="0 0 14 14" aria-hidden="true">
      <path d={SHAPES[shape]} />
    </svg>
  );
}

export function shapeOf(element: Element): Shape {
  if (isDataFrame(element)) return 'table';
  if (element.isTable) return element.dim ? 'matrix' : 'vector';
  if (element.typeOf === 'NULL') return 'nothing';
  return element.isCode ? 'code' : 'list';
}
