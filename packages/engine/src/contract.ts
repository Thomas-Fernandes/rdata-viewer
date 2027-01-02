// What the engine says. Every text is ready to be shown.
import type {
  Arrangement,
  Code,
  Column,
  Element,
  Kind,
  Row,
  Shown,
  Table,
  Values,
  View,
  WrongBounds,
} from '../dist/bindings/answers';

/** Written from crates/explorer by the build. */
export type * from '../dist/bindings/answers';

export interface Failure {
  /**
   * After `stopped` or `closed`, open the file again, from its bytes. With
   * `notStarted`, no file can be read here.
   */
  kind: Kind | 'notStarted' | 'stopped' | 'closed';
  /** The reason, for the person who opens the file. */
  message: string;
}

export type Answer<T> = { ok: true; value: T } | { ok: false; failure: Failure };

/** Positions start at 0. What is outside of a range is left out. */
export interface Questions {
  /** The objects of the file. An `.rds` file has one, without a name. */
  objects(): Element[];
  /** What has a line in the tree under an element, one level down. */
  children(path: string, start: number, end: number): Element[];
  table(path: string): Table;
  /** The headers of some columns. */
  columns(path: string, start: number, end: number): Column[];
  /**
   * Finds the rows of a view, which can take a second. Questions about the same view are
   * then quick. `row` is one of the file, whose position is wanted. Bounds that cannot be
   * read have their own answer, without `rows`: each reason is for the field of its bound.
   */
  arrange(path: string, view: View, row: number | null): Arrangement | WrongBounds;
  rows(path: string, top: number, bottom: number, left: number, right: number, view: View): Row[];
  /** One cell with all its digits, or its whole text. */
  cell(path: string, row: number, column: number, view: View): Shown;
  /**
   * What a column holds in the whole file, for who wants to filter it. The list has the values
   * that contain `find`, in any case.
   */
  values(path: string, column: number, find: string): Values;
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
