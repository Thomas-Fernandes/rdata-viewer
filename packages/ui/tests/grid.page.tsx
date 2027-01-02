import { render } from 'preact';
import { Grid, type Place, type Source } from '../src/grid/Grid';
import { Title } from '../src/Title';

export interface Options {
  rows: number;
  columns: number;
  /** How long an answer takes at most, in milliseconds. */
  slow?: number;
  hasLabels?: boolean;
  /** More than the usual width of a column. */
  hasLongNames?: boolean;
}

/** The column that sorts, and how: no value is the same twice, so the rows turn upside down. */
type Sort = { column: number; isDown: boolean } | undefined;

/** Each cell says where it is in the file, so that a wrong one is seen. */
function sourceOf(
  { rows, columns, slow = 0, hasLabels, hasLongNames }: Options,
  sort?: Sort
): Source {
  const value = (text: string) => ({ text, state: 'value' });
  return {
    rowCount: rows,
    allRows: rows,
    columnCount: columns,
    async read({ top, bottom, left, right }) {
      seen.reads++;
      seen.questions = Math.max(seen.questions, ++waiting);
      await new Promise((resolve) => {
        if (!isStopped) setTimeout(resolve, Math.random() * slow);
      });
      waiting--;
      return {
        headers: range(left, right).map((column) => ({
          name: value(`column ${column}${hasLongNames ? ' of this long table' : ''}`),
          type: value('int'),
          label: hasLabels ? value(`label ${column}`) : null,
          isNumber: column % 2 === 0,
          canSort: column !== 2,
          sort: column === sort?.column ? (sort.isDown ? 'descending' : 'ascending') : undefined,
        })),
        rows: range(top, bottom)
          .map((position) => (sort?.isDown ? rows - 1 - position : position))
          .map((row) => ({
            id: row,
            name: value(`${row + 1}`),
            cells: range(left, right).map((column) => value(`${row}:${column}`)),
          })),
      };
    },
  };
}

const range = (start: number, end: number) =>
  Array.from({ length: end - start }, (_, i) => start + i);

let place: Place = { x: 0, y: 0, widths: new Map() };
/** `questions` is how many waited for their answer at the same time. */
const seen = {
  wrong: 0,
  empty: 0,
  scrolls: 0,
  reads: 0,
  questions: 0,
  sorts: 0,
  menus: 0,
  selected: '',
};
let waiting = 0;
let isStopped = false;
let scrollEnd = 0;
addEventListener('scroll', () => see(300), true);
// Browsers leave it out when the page itself scrolls.
addEventListener('scrollend', () => see(0), true);
function see(rest: number) {
  scrollEnd = performance.now() + rest;
  if (rest > 0) seen.scrolls++;
}

/** When the browser does not scroll any more, and every cell has its text. */
async function settled(): Promise<void> {
  const cells = () => [...document.querySelectorAll('.grid-cell')];
  do await new Promise(requestAnimationFrame);
  while (
    performance.now() < scrollEnd ||
    cells().length === 0 ||
    cells().some((cell) => !cell.textContent)
  );
}

let isDown = false;
/** The row of the file that is at this position, when the arrow of the first header is right. */
function rowAt(position: number): number {
  const count = Number(document.querySelector('[role=grid]')?.getAttribute('aria-rowcount')) - 1;
  const first = document.querySelector('.grid-head[aria-colindex="2"]');
  if (first) isDown = first.getAttribute('aria-sort') === 'descending';
  return isDown ? count - 1 - position : position;
}

/** What is wrong on the screen at this moment. */
function look() {
  const rows = [...document.querySelectorAll('.grid-body .grid-row')];
  const at = (element: Element, name: string) => Number(element.getAttribute(name)) - 2;
  const cells = rows.flatMap((row) =>
    [...row.querySelectorAll('.grid-cell')].map((cell) => ({
      text: cell.textContent,
      right: `${rowAt(at(row, 'aria-rowindex'))}:${at(cell, 'aria-colindex')}`,
    }))
  );
  if (cells.some(({ text, right }) => text && text !== right)) seen.wrong++;
  if (cells.length === 0 || cells.some(({ text }) => !text)) seen.empty++;
  requestAnimationFrame(look);
}

/** The rows that are entirely on the screen. */
function visible() {
  const body = document.querySelector('.grid-body')?.getBoundingClientRect() ?? new DOMRect();
  const rows = [...document.querySelectorAll('.grid-body .grid-row')]
    .filter((row) => {
      const { top, bottom } = row.getBoundingClientRect();
      return top >= body.top - 0.5 && bottom <= body.bottom + 0.5;
    })
    .map((row) => Number(row.getAttribute('aria-rowindex')) - 2);
  return { first: rows[0] ?? -1, last: rows.at(-1) ?? -1 };
}

/** How many pixels are hidden above the screen, in a table with rows of 24. */
function top(): number {
  const body = document.querySelector('.grid-body')?.getBoundingClientRect() ?? new DOMRect();
  const row = document.querySelector('.grid-body .grid-row');
  const index = Number(row?.getAttribute('aria-rowindex')) - 2;
  return index * 24 + body.top - (row?.getBoundingClientRect().top ?? 0);
}

/** The colours in a part of a PNG image. */
async function coloursOf(
  base64: string,
  [x, y, width, height]: [x: number, y: number, width: number, height: number]
): Promise<string[]> {
  const bytes = Uint8Array.from(atob(base64), (letter) => letter.charCodeAt(0));
  const image = await createImageBitmap(new Blob([bytes]));
  const context = new OffscreenCanvas(image.width, image.height).getContext('2d');
  context?.drawImage(image, 0, 0);
  const pixels = context?.getImageData(x, y, width, height).data ?? [];
  const colours = range(0, pixels.length / 4).map((i) => pixels.slice(i * 4, i * 4 + 3).join());
  return [...new Set(colours)];
}

let version = 0;
const page = {
  seen,
  settled,
  visible,
  top,
  coloursOf,
  /** No question has an answer any more. */
  stop() {
    isStopped = true;
  },
  start(options: Options) {
    version++;
    show(options);
    requestAnimationFrame(look);
  },
};
function show(options: Options, sort?: Sort) {
  render(
    <Grid
      key={version}
      source={sourceOf(options, sort)}
      place={place}
      label="Values"
      corner=""
      onSelect={() => {
        if (place.cell) seen.selected = `${rowAt(place.cell.row)}:${place.cell.column}`;
      }}
      onSort={(column) => {
        seen.sorts++;
        const isDown = sort?.column === column && !sort.isDown;
        const { cell } = place;
        const row = cell?.id === undefined || !isDown ? cell?.id : options.rows - 1 - cell.id;
        place = { ...place, y: 0, cell: cell && row !== undefined ? { ...cell, row } : undefined };
        show(options, { column, isDown });
      }}
      drawHeader={(header, _, hasLabel) => (
        <Title header={header} hasLabel={hasLabel} onMenu={() => seen.menus++} />
      )}
    />,
    document.body
  );
}
export type GridPage = typeof page;
Object.assign(window, { page });
