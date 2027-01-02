/** A text, and how it looks: the grid puts `state` in the class of the cell. */
export interface Text {
  text: string;
  state: string;
}

export interface Header {
  name: Text;
  /** Next to the name. */
  type: Text;
  /** Under the name. */
  label: Text | null;
  isNumber: boolean;
  canSort: boolean;
  /** Set when the rows are in the order of this column. */
  sort?: 'ascending' | 'descending' | undefined;
}

export interface Row {
  /** The same in any order of the rows. */
  id: number;
  name: Text;
  cells: Text[];
}

export interface Area {
  top: number;
  bottom: number;
  left: number;
  right: number;
}

/** A part of the table. */
export interface Part {
  headers: Header[];
  rows: Row[];
}

/** What the grid shows. Nothing when it cannot be read: these cells stay empty. */
export interface Source {
  rowCount: number;
  /** Without filters: there is room for the names of all of them. */
  allRows: number;
  columnCount: number;
  read(area: Area): Promise<Part | undefined>;
}

/** What is in memory. */
export interface Loaded extends Area, Part {}

const MORE_COLUMNS = 5;

/** Asks for one area at a time, a little larger than the screen. */
export class Loader {
  loaded: Loaded = { top: 0, bottom: 0, left: 0, right: 0, headers: [], rows: [] };
  private isAsking = false;

  constructor(
    private readonly source: Source,
    /** An area has come. Another one may be wanted since. */
    private readonly done: () => void
  ) {}

  has({ top, bottom, left, right }: Area): boolean {
    const { loaded } = this;
    return (
      loaded.top <= top && loaded.bottom >= bottom && loaded.left <= left && loaded.right >= right
    );
  }

  async ask(wanted: Area): Promise<void> {
    if (this.isAsking) return;
    this.isAsking = true;
    const area = this.around(wanted);
    const part = (await this.source.read(area)) ?? { headers: [], rows: [] };
    this.loaded = { ...area, ...part };
    this.isAsking = false;
    this.done();
  }

  private around({ top, bottom, left, right }: Area): Area {
    const more = Math.ceil((bottom - top) / 2);
    return {
      top: Math.max(0, top - more),
      bottom: Math.min(this.source.rowCount, bottom + more),
      left: Math.max(0, left - MORE_COLUMNS),
      right: Math.min(this.source.columnCount, right + MORE_COLUMNS),
    };
  }
}
