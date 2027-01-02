import { Axis } from './axis';
import { type Cell, move, type Spot } from './keys';
import { type Area, type Header, type Loaded, Loader, type Source } from './loader';
import { Track } from './track';

/** What the grid needs to come back as it was. */
export interface Place {
  /** In columns and in rows: their sizes may change. */
  x: number;
  y: number;
  /** The selected one, with the `id` of its row once it has come. */
  cell?: (Cell & { id?: number | undefined }) | undefined;
  /** The column whose header has the keys. The selected cell stays. */
  header?: number | undefined;
  /** The widths that the user chose, of columns and of the names of the rows. */
  widths: Map<number, number>;
  names?: number;
}

/** What is on the screen, and what a click on it means: all from the same moment. */
interface Picture extends Area {
  place: Place;
  /** How much of the first column and of the first row is hidden. */
  x: number;
  y: number;
  loaded: Loaded;
}

/** The widths that texts need. */
export interface Ruler {
  cells(texts: string[]): number;
  header(header: Header): number;
}

const USUAL_WIDTH = 142;
const USUAL_HEIGHT = 24;
const NARROWEST = 40;
/** A picture stays until the next one is ready, but not longer than this. */
const LATE = 100;

/** All that the grid knows, without the elements of the page. */
export class Sheet {
  readonly columns: Track;
  rows: Track;
  /** The whole size, with the names and the headers. */
  width = 0;
  height = 0;
  hasLabels = false;
  picture: Picture;
  /** The width that the names of the rows need. */
  private neededNames: number | undefined;
  private loader: Loader;
  private readonly allRows: number;
  private late: ReturnType<typeof setTimeout> | undefined;

  constructor(
    source: Source,
    private place: Place,
    private readonly ruler: Ruler,
    private readonly redraw: () => void
  ) {
    const columns = new Axis(source.columnCount, USUAL_WIDTH, new Map(place.widths));
    this.columns = new Track(columns, columns.positionOf(place.x));
    this.rows = rowsAt(place.y, source.rowCount, USUAL_HEIGHT);
    this.loader = new Loader(source, () => this.arrive());
    this.allRows = source.allRows;
    this.picture = this.take();
  }

  get names(): number {
    return Math.min(this.place.names ?? this.neededNames ?? USUAL_WIDTH, this.width / 2);
  }

  headerOf(column: number): Header | undefined {
    const { headers, left } = this.picture.loaded;
    return headers[column - left];
  }

  /** What has the keys, when it is on the screen. */
  get active(): Spot | undefined {
    const { top, bottom, left, right, place } = this.picture;
    const spot = spotIn(place);
    if (!spot || spot.column < left || spot.column >= right) return undefined;
    return spot.row === undefined || (spot.row >= top && spot.row < bottom) ? spot : undefined;
  }

  /** The rows on the screen are about to leave it. */
  get isTurning(): boolean {
    return this.picture.place !== this.place;
  }

  /** Shows other rows of the same columns. The old ones stay until they come. */
  turnTo(source: Source, place: Place): void {
    if (place === this.place) return;
    const { axis, view } = this.rows;
    this.rows = rowsAt(place.y, source.rowCount, axis.usual);
    this.rows.view = view;
    this.place = place;
    this.loader = new Loader(source, () => this.arrive());
    clearTimeout(this.late);
    this.update();
  }

  resize(size: { width: number; height: number }, body: number, row: number): void {
    const { axis, position, isAtEnd } = this.rows;
    if (row !== axis.usual) this.rows = rowsAt(axis.placeOf(position), axis.count, row);
    this.width = size.width;
    this.height = size.height;
    this.rows.view = body;
    this.rows.goTo(isAtEnd ? this.rows.axis.length : this.rows.position);
    this.arrange();
  }

  resizeColumn(column: number, width: number): void {
    const chosen = Math.max(NARROWEST, width);
    this.place.widths.set(column, chosen);
    this.columns.axis.resize(column, chosen);
    this.arrange();
  }

  resizeNames(width: number): void {
    this.place.names = Math.max(NARROWEST, width);
    this.arrange();
  }

  scroll(x: number, y: number, isWheel: boolean): void {
    const hasMoved = this.columns.scroll(x, isWheel);
    if (this.rows.scroll(y, isWheel) || hasMoved) this.update();
  }

  select({ row: wanted, column }: Spot): void {
    // Without rows, there are only headers.
    const row = this.rows.axis.count > 0 ? wanted : undefined;
    this.place.header = row === undefined ? column : undefined;
    if (row !== undefined) {
      this.place.cell = { row, column };
      this.rows.reveal(row);
    }
    this.columns.reveal(column);
    this.update();
    this.redraw();
  }

  /** Where a key goes. */
  spotFrom(event: KeyboardEvent): Spot | undefined {
    const { rows, columns } = this;
    const spot = spotIn(this.place);
    const last = { row: rows.axis.count - 1, column: columns.axis.count - 1 };
    if (last.column < 0) return undefined;
    const first = { row: rows.visible[0], column: columns.visible[0] };
    if (!spot && !event.altKey && event.key.startsWith('Arrow')) return first;

    const page = Math.max(1, Math.floor(rows.view / rows.axis.usual));
    const from = spot ?? first;
    const to = move(event, from, page, last);
    if (this.isTurning || to?.row === undefined || from.row === undefined) return to;
    // As a spreadsheet does, the cell stays where it was on the screen.
    if (event.key.startsWith('Page')) {
      rows.goTo(rows.position + (to.row - from.row) * rows.axis.usual);
    }
    return to;
  }

  private arrive(): void {
    this.hasLabels ||= this.loader.loaded.headers.some((header) => header.label);
    const active = spotIn(this.place)?.column;
    const isWhole = active !== undefined && this.columns.isWhole(active);
    this.arrange(isWhole ? active : undefined);
  }

  /**
   * Gives their width to new columns. What is on the left of the screen stays
   * there, unless this would hide the column that is `kept`.
   */
  private arrange(kept?: number): void {
    const { columns, allRows, ruler } = this;
    const { axis } = columns;
    const { loaded } = this.loader;
    const start = axis.placeOf(columns.position);
    for (const [i, header] of loaded.headers.entries()) {
      if (axis.hasSize(loaded.left + i)) continue;
      const cells = loaded.rows.map((row) => row.cells[i]?.text ?? '');
      const [least, most] = axis.count === 1 ? [300, 900] : [112, 330];
      const width = Math.max(ruler.header(header), ruler.cells(cells));
      axis.resize(loaded.left + i, Math.min(most, Math.max(least, width)));
    }
    if (loaded.rows.length > 0) {
      const names = [`${allRows}`, ...loaded.rows.map((row) => row.name.text)];
      this.neededNames ??= Math.min(300, Math.max(48, ruler.cells(names)));
    }
    columns.view = this.width - this.names;
    columns.position = axis.positionOf(start);
    // Until the widths are known, the end is not.
    if (loaded.headers.length > 0) columns.goTo(columns.position);
    if (kept !== undefined) columns.reveal(kept);
    this.update();
  }

  private update(): void {
    const { rows, columns, place, area } = this;
    place.x = columns.axis.placeOf(columns.position);
    place.y = rows.axis.placeOf(rows.position);
    if (this.loader.has(area)) {
      this.show();
    } else {
      if (!this.isTurning) this.late ??= setTimeout(() => this.show(), LATE);
      this.loader.ask(area);
    }
  }

  private show(): void {
    clearTimeout(this.late);
    this.late = undefined;
    this.picture = this.take();
    const { place, loaded } = this.picture;
    if (place.cell) place.cell.id ??= loaded.rows[place.cell.row - loaded.top]?.id;
    this.redraw();
  }

  private get area(): Area {
    const [top, bottom] = this.rows.visible;
    const [left, right] = this.columns.visible;
    return { top, bottom, left, right };
  }

  private take(): Picture {
    const { place, rows, columns, area, loader } = this;
    return {
      ...area,
      place,
      x: sharp(columns.position - columns.axis.start(area.left)),
      y: sharp(rows.position - rows.axis.start(area.top)),
      loaded: loader.loaded,
    };
  }
}

function rowsAt(place: number, count: number, height: number): Track {
  const axis = new Axis(count, height);
  return new Track(axis, axis.positionOf(place));
}

function spotIn({ cell, header }: Place): Spot | undefined {
  return header === undefined ? cell : { column: header };
}

/** Between two pixels of the screen, lines are blurred. */
function sharp(length: number): number {
  return Math.round(length * devicePixelRatio) / devicePixelRatio;
}
