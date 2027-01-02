// What the engine says. Every text is ready to be shown.
import type { Code, Column, Element, Kind, Row, Shown, Table } from '../dist/bindings/answers';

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
