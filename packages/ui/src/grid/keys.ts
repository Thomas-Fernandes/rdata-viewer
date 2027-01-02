export interface Cell {
  row: number;
  column: number;
}

/** What has the keys: a cell or, without a row, the header of a column. */
export interface Spot {
  row?: number | undefined;
  column: number;
}

/** Where a key goes, as in a spreadsheet. The headers are above the first row. */
export function move(
  { key, ctrlKey, metaKey, altKey }: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey'>,
  { row, column }: Spot,
  page: number,
  last: Cell
): Spot | undefined {
  // It opens a menu there. VS Code goes back and forward with the others.
  if (altKey) return key === 'ArrowDown' ? { row, column } : undefined;
  const isFar = ctrlKey || metaKey;
  switch (key) {
    case 'ArrowUp':
      return { row: row ? (isFar ? 0 : row - 1) : undefined, column };
    case 'ArrowDown':
      return { row: isFar ? last.row : Math.min(last.row, (row ?? -1) + 1), column };
    case 'ArrowLeft':
      return { row, column: isFar ? 0 : Math.max(0, column - 1) };
    case 'ArrowRight':
      return { row, column: isFar ? last.column : Math.min(last.column, column + 1) };
    case 'Home':
      return { row: isFar ? 0 : row, column: 0 };
    case 'End':
      return { row: isFar ? last.row : row, column: last.column };
    // With Ctrl, they change the tab.
    case 'PageUp':
      return isFar ? undefined : { row: row && Math.max(0, row - page), column };
    case 'PageDown':
      return isFar ? undefined : { row: Math.min(last.row, (row ?? -1) + page), column };
    default:
      return undefined;
  }
}
