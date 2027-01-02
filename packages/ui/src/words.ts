import type { Column, Element, Failure, Filter, Table } from '@rdata-viewer/engine';

export function plural(count: number, word: string): string {
  return `${count.toLocaleString('en')} ${word}${count === 1 ? '' : 's'}`;
}

export function sizeOf(bytes: number): string {
  if (bytes < 1000) return plural(bytes, 'byte');
  const units = ['kB', 'MB', 'GB'];
  const power = Math.min(units.length, Math.floor(Math.log10(bytes) / 3));
  const size = bytes / 1000 ** power;
  return `${size.toFixed(size < 10 ? 1 : 0)} ${units[power - 1]}`;
}

/** `153 × 6`, or how many elements. */
export function dimensions({ dim, length }: Element): string {
  if (dim) return dim.map((size) => size.toLocaleString('en')).join(' × ');
  return length === null ? '' : length.toLocaleString('en');
}

/** `12 of 344 rows`, when filters hide the others. */
export function rowsOf({ dim }: Element, { rows }: Table, shown: number): string {
  const all = plural(rows, dim?.[1] === undefined ? 'value' : 'row');
  return shown === rows ? all : `${shown.toLocaleString('en')} of ${all}`;
}

/** The size of a table. One of its columns can hold several of those on the screen. */
export function countOf(element: Element, table: Table, shown: number): string {
  const rows = rowsOf(element, table, shown);
  const columns = element.dim?.[1];
  return columns === undefined ? rows : `${rows} · ${plural(columns, 'column')}`;
}

/** What a filter keeps: `≥ 30, or missing`. */
export function filterText({ test, keepsValues, keepsMissing }: Filter): string {
  if (!keepsValues) return keepsMissing ? 'missing' : 'nothing';
  if (!test) return 'not missing';
  const { from, to } = test;
  const range = from === null ? `≤ ${to}` : to === null ? `≥ ${from}` : `${from} to ${to}`;
  return keepsMissing ? `${range}, or missing` : range;
}

/** What is under an element, as R counts it: `3 elements · 1 attribute`. */
export function contentOf({ dim, length, children }: Element, known: Element[]): string {
  const first = known[0]?.role;
  const isItem = first === 'element' || first === 'column' || first === 'variable';
  const slices = length && dim && dim.length > 2 ? dim.slice(2).reduce((a, b) => a * b) : 0;
  const others = children - slices - (isItem ? (length ?? 0) : 0);
  const itemName = slices ? 'value' : 'element';
  return [
    length !== null && plural(length, isItem ? first : itemName),
    slices > 0 && plural(slices, 'slice'),
    others > 0 && plural(others, known.at(-1)?.role === 'slot' ? 'slot' : 'attribute'),
  ]
    .filter(Boolean)
    .join(' · ');
}

/** Short names, as tibbles print them. */
const TYPES: Record<string, string> = {
  integer: 'int',
  numeric: 'dbl',
  double: 'dbl',
  character: 'chr',
  logical: 'lgl',
  complex: 'cpl',
  factor: 'fct',
  ordered: 'ord',
  Date: 'date',
  POSIXct: 'dttm',
  POSIXlt: 'dttm',
  difftime: 'drtn',
  hms: 'time',
  integer64: 'int64',
  haven_labelled: 'labelled',
  tbl_df: 'tibble',
};

export function typeOf({ class: [first = ''], typeOf }: Column): string {
  return TYPES[first] ?? (first || typeOf);
}

/** The place of a cell, as R writes it. The screen shows one slice of an array. */
export function placeOf(
  name: string,
  { dim }: Element,
  { row, column }: { row: number; column: number },
  slice = 0
): string {
  const sides = dim ?? [];
  const positions = sides.length < 2 ? [row] : [row, column];
  let rest = slice;
  for (const size of sides.slice(2)) {
    positions.push(rest % size);
    rest = Math.floor(rest / size);
  }
  return `${name}[${positions.map((position) => position + 1).join(', ')}]`;
}

export function isDataFrame(element: Element): boolean {
  return element.class.includes('data.frame');
}

const TITLES: Partial<Record<Failure['kind'], string>> = {
  notR: 'This is not an R file',
  incomplete: 'This file is incomplete',
  damaged: 'This file is damaged',
  unsupported: 'This file cannot be read yet',
  tooLarge: 'This file is too large',
  notStarted: 'R files cannot be read here',
  stopped: 'This file cannot be read',
};

export function titleOf({ kind }: Failure): string {
  return TITLES[kind] ?? 'This cannot be shown';
}

export function capitalize(text: string): string {
  return `${text.charAt(0).toUpperCase()}${text.slice(1)}`;
}

/** In one line. */
export function reasonOf(failure: Failure): string {
  return `${titleOf(failure)}. ${adviceOf(failure)}`;
}

/** What the title of a failure does not say. */
export function adviceOf({ kind, message }: Failure): string {
  if (kind === 'notR') return 'It may be another kind of file, in spite of its name.';
  const text = `${capitalize(message)}.`;
  return kind === 'incomplete' ? `${text} Download it or save it again.` : text;
}
