// What the engine says. Every text is ready to be shown. The types of the answers
// are those of crates/explorer, which explains them.

export interface Shown {
  text: string;
  /**
   * - `missing`: `NA`. A text can also be made of these two letters.
   * - `unreadable`: the text says what is there, or why.
   * - `stored`: as the file stores it. R may print it in another way.
   * - `cut`: the start of something longer.
   */
  state: 'value' | 'missing' | 'unreadable' | 'stored' | 'cut';
}

/** One line of the tree. */
export interface Element {
  path: string;
  name: Shown;
  role:
    | 'object'
    | 'element'
    | 'column'
    | 'variable'
    | 'slot'
    | 'attribute'
    | 'slice'
    | 'environment';
  class: string[];
  typeOf: string;
  dim: number[] | null;
  /** `null` when the file does not say it. */
  length: number | null;
  preview: Shown;
  isTable: boolean;
  /** How many elements are under this one. */
  children: number;
}

export interface Table {
  rows: number;
  columns: number;
  /** The names of the two sides, as in the result of `table()`. */
  rowTitle: Shown | null;
  columnTitle: Shown | null;
}

/** The header of a column. */
export interface Column {
  path: string;
  name: Shown;
  class: string[];
  typeOf: string;
  label: Shown | null;
  zone: string | null;
  /** Aligned on the right. */
  isNumber: boolean;
  /** The cells show what the file stores: R may print them in another way. */
  isStored: boolean;
}

export interface Row {
  name: Shown;
  cells: Shown[];
}

export interface Code {
  text: string;
  /** What its author wrote, the same written again, or only a part of it. */
  origin: 'source' | 'deparsed' | 'partial';
}

export interface Failure {
  /**
   * Why a file cannot be opened: `notR`, `incomplete`, `damaged`, `unsupported`
   * or `tooLarge`. Why something in it cannot be shown: `tooMuch`, `notFound`,
   * `notATable` or `notCode`. After `stopped` or `closed`, open the file again.
   * With `notStarted`, no file can be read.
   */
  kind:
    | 'notR'
    | 'incomplete'
    | 'damaged'
    | 'unsupported'
    | 'tooLarge'
    | 'tooMuch'
    | 'notFound'
    | 'notATable'
    | 'notCode'
    | 'notStarted'
    | 'stopped'
    | 'closed';
  /** For the person who opens the file. */
  message: string;
}

export type Answer<T> = { ok: true; value: T } | { ok: false; failure: Failure };

/** Positions start at 0. What is outside of a range is left out. */
export interface Questions {
  /** The objects of the file. An `.rds` file has one, without a name. */
  objects(): Element[];
  /** What is under an element, one level down. */
  children(path: string, start: number, end: number): Element[];
  table(path: string): Table;
  /** The headers of some columns. */
  columns(path: string, start: number, end: number): Column[];
  rows(path: string, top: number, bottom: number, left: number, right: number): Row[];
  /** One cell with all its digits, or its whole text. */
  cell(path: string, row: number, column: number): Shown;
  /** The code of a function, a formula or a call. */
  code(path: string): Code;
}

/** An open file. */
export type Explorer = {
  [Name in keyof Questions]: (
    ...args: Parameters<Questions[Name]>
  ) => Promise<Answer<ReturnType<Questions[Name]>>>;
} & {
  /** Gives its memory back. */
  close(): void;
};

/** A file in the memory of JavaScript, for the module. */
export interface Source {
  /** Copies what is at this position, and returns how many bytes. */
  read(position: number, buffer: Uint8Array): number;
}
