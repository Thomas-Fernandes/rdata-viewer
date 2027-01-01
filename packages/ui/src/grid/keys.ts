export interface Cell {
  row: number;
  column: number;
}

/** Where a key goes from a cell, as in a spreadsheet. */
export function move(
  { key, ctrlKey, metaKey, altKey }: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey'>,
  { row, column }: Cell,
  page: number,
  last: Cell
): Cell | undefined {
  // VS Code goes back and forward with it.
  if (altKey) return undefined;
  const isFar = ctrlKey || metaKey;
  switch (key) {
    case 'ArrowUp':
      return { row: isFar ? 0 : Math.max(0, row - 1), column };
    case 'ArrowDown':
      return { row: isFar ? last.row : Math.min(last.row, row + 1), column };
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
      return isFar ? undefined : { row: Math.max(0, row - page), column };
    case 'PageDown':
      return isFar ? undefined : { row: Math.min(last.row, row + page), column };
    default:
      return undefined;
  }
}
