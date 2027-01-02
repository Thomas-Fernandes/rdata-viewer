import type { ComponentChildren } from 'preact';
import { useId, useLayoutEffect, useRef, useState } from 'preact/hooks';
import { followBars, putBars } from './bars';
import type { Cell, Spot } from './keys';
import type { Header, Source } from './loader';
import { rulerOf } from './ruler';
import { type Place, Sheet } from './sheet';
import type { Track } from './track';

export type { Cell, Header, Place, Source };

interface Props {
  /** Another one must have the same columns. Its rows come all at once. */
  source: Source;
  /** Where to start, for each source. The grid keeps it up to date. */
  place: Place;
  label: string;
  /** Above the names of the rows. */
  corner: string;
  /** The user has chosen a cell, or a header. */
  onSelect(): void;
  onSort(column: number): void;
  /** Draws what is above a column. Alt+↓ presses its button. */
  drawHeader(header: Header | undefined, column: number, hasLabels: boolean): ComponentChildren;
}

/** Shows a table of any size. To show another one, give it another `key`. */
export function Grid(props: Props) {
  const { source, place, label, corner, onSelect, onSort, drawHeader } = props;
  const id = useId();
  const grid = useRef<HTMLDivElement>(null);
  const header = useRef<HTMLDivElement>(null);
  /** As high as a row. */
  const height = useRef<HTMLDivElement>(null);
  /** The column whose button is pressed once on the screen, unless the user does something else. */
  const opening = useRef<number | undefined>(undefined);
  const [, redraw] = useState({});
  const [sheet] = useState(() => new Sheet(source, place, rulerOf(grid), () => redraw({})));
  useLayoutEffect(() => {
    if (!grid.current || !header.current || !height.current) return;
    const unfocus = takeKeys(grid.current);
    const unfollow = followBars(grid.current, sheet);
    const unwatch = watchSize(grid.current, header.current, height.current, sheet);
    return () => {
      unfocus();
      unfollow();
      unwatch();
    };
  }, [sheet]);
  useLayoutEffect(() => {
    const unused = new AbortController();
    const forget = () => {
      opening.current = undefined;
    };
    for (const act of ['keydown', 'pointerdown', 'wheel']) {
      addEventListener(act, forget, { capture: true, signal: unused.signal });
    }
    return () => unused.abort();
  }, []);
  useLayoutEffect(() => sheet.turnTo(source, place), [place]);
  useLayoutEffect(() => {
    if (grid.current) putBars(grid.current, sheet);
    const button = document.querySelector<HTMLElement>(`#${id}-header-${opening.current} button`);
    if (!button) return;
    opening.current = undefined;
    button.click();
  });

  function click({ target }: MouseEvent) {
    const cell = target instanceof Element ? target.closest('.grid-cell') : null;
    const line = cell?.closest('.grid-row');
    if (cell && line) select({ row: indexOf(line, 'row'), column: indexOf(cell, 'col') });
  }
  function press(event: KeyboardEvent) {
    if (event.key === 'Enter' && place.header !== undefined) sort(place.header);
    const spot = sheet.spotFrom(event);
    if (!spot) return;
    event.preventDefault();
    if (!select(spot) || !event.altKey) return;
    opening.current = spot.column;
    redraw({});
  }
  function sort(column: number) {
    if (sheet.headerOf(column)?.canSort) onSort(column);
  }
  /** Not while the rows are about to change. */
  function select(spot: Spot): boolean {
    if (sheet.isTurning) return false;
    sheet.select(spot);
    onSelect();
    return true;
  }

  const { picture, rows, columns, names, width, active } = sheet;
  const shown = between(picture.left, picture.right);
  const widths = [names, ...shown.map((column) => columns.axis.size(column))];
  return (
    <div
      class="grid"
      ref={grid}
      role="grid"
      tabIndex={0}
      aria-label={label}
      aria-rowcount={rows.axis.count + 1}
      aria-colcount={source.columnCount + 1}
      aria-activedescendant={active && `${id}-${active.row ?? 'header'}-${active.column}`}
      onKeyDown={press}
    >
      {/* In another size, the browser has no reason to move the scrollbars. */}
      <div style={{ width: beyond(columns), height: beyond(rows) }}>
        <div
          class="grid-view"
          style={{
            width: px(width),
            height: px(sheet.height),
            '--x': px(picture.x),
            '--columns': widths.map(px).join(' '),
          }}
        >
          <div class="grid-header grid-row" ref={header} role="row" aria-rowindex={1}>
            <div class="grid-name" role="columnheader" aria-colindex={1}>
              {corner}
              <Edge width={names} onDrag={(to) => sheet.resizeNames(to)} />
            </div>
            {shown.map((column) => (
              <Head key={column} id={id} column={column} sheet={sheet} onSort={sort}>
                {drawHeader(sheet.headerOf(column), column, sheet.hasLabels)}
              </Head>
            ))}
          </div>
          <div class="grid-body" role="rowgroup" onClick={click}>
            <div class="grid-height" ref={height} />
            <div style={{ transform: `translateY(${px(-picture.y)})` }}>
              {between(picture.top, picture.bottom).map((row) => (
                <Line key={row} id={id} row={row} shown={shown} sheet={sheet} />
              ))}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

interface HeadProps {
  id: string;
  column: number;
  sheet: Sheet;
  children: ComponentChildren;
  onSort(column: number): void;
}

/** A click sorts, except on the edge. */
function Head({ id, column, sheet, children, onSort }: HeadProps) {
  const { name, type, label, canSort, sort } = sheet.headerOf(column) ?? {};
  const texts = [name, type, label].flatMap((text) => text?.text ?? []);
  const isActive = column === sheet.picture.place.header;
  return (
    <div
      id={`${id}-header-${column}`}
      class={`grid-head${canSort ? ' can-sort' : ''}${isActive ? ' is-active' : ''}`}
      role="columnheader"
      aria-label={texts.join(' ')}
      aria-colindex={column + 2}
      aria-sort={sort}
      onClick={() => onSort(column)}
      title={label ? `${name?.text}\n${label.text}` : name?.text}
    >
      {children}
      <Edge
        width={sheet.columns.axis.size(column)}
        onDrag={(to) => sheet.resizeColumn(column, to)}
      />
    </div>
  );
}

interface LineProps {
  id: string;
  row: number;
  shown: number[];
  sheet: Sheet;
}

function Line({ id, row, shown, sheet }: LineProps) {
  const { loaded, place } = sheet.picture;
  const { top, left, rows } = loaded;
  const line = rows[row - top];
  return (
    <div class="grid-row" role="row" aria-rowindex={row + 2}>
      <div class={`grid-name is-${line?.name.state}`} role="rowheader" aria-colindex={1}>
        {line?.name.text}
      </div>
      {shown.map((column) => {
        const cell = line?.cells[column - left];
        const isNumber = sheet.headerOf(column)?.isNumber;
        return (
          <div
            key={column}
            id={`${id}-${row}-${column}`}
            class={`grid-cell is-${cell?.state}${isNumber ? ' is-number' : ''}`}
            role="gridcell"
            aria-colindex={column + 2}
            aria-selected={row === place.cell?.row && column === place.cell.column}
          >
            {cell?.text}
          </div>
        );
      })}
    </div>
  );
}

/** The side of a header, that changes its width. */
function Edge({ width, onDrag }: { width: number; onDrag(width: number): void }) {
  function drag(event: PointerEvent & { currentTarget: HTMLElement }) {
    const { currentTarget: edge, clientX, pointerId } = event;
    edge.setPointerCapture(pointerId);
    // It comes at the end of a drag, and must not sort.
    edge.onclick = (click) => click.stopPropagation();
    edge.onpointermove = (to) => onDrag(width + to.clientX - clientX);
    edge.onlostpointercapture = () => {
      edge.onpointermove = null;
    };
  }
  return <div class="grid-edge" onPointerDown={drag} />;
}

/** The keys work at once, unless the user is somewhere else, in the page or out of it. */
function takeKeys(grid: HTMLElement): () => void {
  const take = () => {
    const isFree = document.hasFocus() && document.activeElement === document.body;
    if (isFree) grid.focus({ preventScroll: true });
  };
  take();
  addEventListener('focus', take);
  return () => removeEventListener('focus', take);
}

function watchSize(
  grid: HTMLElement,
  header: HTMLElement,
  row: HTMLElement,
  sheet: Sheet
): () => void {
  // Without the scrollbars. It is less exact, but the first rows do not wait for the observer.
  let size = { width: grid.clientWidth, height: grid.clientHeight };
  const resize = () => {
    const heightOf = (element: HTMLElement) => element.getBoundingClientRect().height;
    // Nothing has a size in a page that is not displayed.
    if (heightOf(row) > 0) sheet.resize(size, size.height - heightOf(header), heightOf(row));
  };
  resize();
  const observer = new ResizeObserver((entries) => {
    size = entries.find(({ target }) => target === grid)?.contentRect ?? size;
    resize();
  });
  for (const element of [grid, header, row]) observer.observe(element);
  return () => observer.disconnect();
}

/** ARIA counts from 1, with the headers. */
function indexOf(element: Element, axis: 'row' | 'col'): number {
  return Number(element.getAttribute(`aria-${axis}index`)) - 2;
}

function between(start: number, end: number): number[] {
  return Array.from({ length: end - start }, (_, i) => start + i);
}

const px = (length: number) => `${length}px`;
const beyond = ({ mostBar }: Track) => `calc(100% + ${mostBar}px)`;
