import type { Answer, Column, Element, Failure, Shown } from '@rdata-viewer/engine';
import { useLayoutEffect, useState } from 'preact/hooks';
import { type Cell, Grid, type Header, type Source } from './grid/Grid';
import { Notice } from './Message';
import { Status } from './Status';
import type { Screen, Session } from './session';
import { adviceOf, countOf, reasonOf, typeOf } from './words';

interface Props {
  session: Session;
  screen: Extract<Screen, { kind: 'table' }>;
  size: string;
}

/** To show another table, give it another `key`. */
export function Table({ session, screen, size }: Props) {
  const { element, table, place } = screen;
  const name = session.nameOf(element);
  const [cell, select] = useState(place.cell);
  const [failure, fail] = useState<Failure>();
  const [hasUnreadable, warn] = useState(false);
  const [source] = useState(() => sourceOf(session, screen, name, fail, () => warn(true)));
  const corner = [table.rowTitle, table.columnTitle].map((title) => title?.text).filter(Boolean);
  return (
    <>
      {(failure || hasUnreadable) && (
        <Notice>
          {failure
            ? `These cells cannot be shown. ${adviceOf(failure)}`
            : 'Some text cannot be read yet. Those cells are marked.'}
        </Notice>
      )}
      <Grid
        source={source}
        place={place}
        label={name}
        corner={corner.join(' / ')}
        onSelect={(cell) => {
          // Only one thing is selected, and can be copied.
          getSelection()?.removeAllRanges();
          select(cell);
        }}
      />
      <Status count={countOf(element, table)} size={size}>
        {cell && <Exact session={session} element={element} cell={cell} />}
      </Status>
    </>
  );
}

/** The cells of a table, and their headers. */
function sourceOf(
  session: Session,
  { element, table }: Props['screen'],
  name: string,
  onFailure: (failure: Failure | undefined) => void,
  onUnreadable: () => void
): Source {
  const headerOf = (column: Column): Header => ({
    // A vector is a table of one column, without a name.
    name: element.dim?.[1] === undefined ? { text: name, state: 'value' } : column.name,
    type: { text: typeOf(column), state: column.isStored ? 'stored' : 'value' },
    label: column.label,
    isNumber: column.isNumber,
  });
  return {
    rowCount: table.rows,
    columnCount: table.columns,
    async read({ top, bottom, left, right }) {
      const [columns, rows] = await Promise.all([
        session.ask('columns', element.path, left, right),
        session.ask('rows', element.path, top, bottom, left, right, { sort: null }),
      ]);
      if (!columns.ok) return void onFailure(columns.failure);
      if (!rows.ok) return void onFailure(rows.failure);
      onFailure(undefined);
      if (rows.value.some(({ cells }) => cells.some(({ state }) => state === 'unreadable'))) {
        onUnreadable();
      }
      return {
        headers: columns.value.map(headerOf),
        rows: rows.value.map(({ name, cells }) => ({
          name,
          cells: cells.map((cell, i) => mark(cell, columns.value[i])),
        })),
      };
    },
  };
}

/** The engine says once for a whole column that its values are those of the file. */
function mark(cell: Shown, column: Column | undefined): Shown {
  return column?.isStored && cell.state === 'value' ? { ...cell, state: 'stored' } : cell;
}

const NOTES: Partial<Record<Shown['state'], string>> = {
  cut: 'only its start: the rest cannot be shown yet',
  stored: 'as the file stores it: R may print it in another way',
  unreadable: 'its encoding is not known',
};

/** What the line at the bottom says about the selected cell. */
interface Selected {
  place: string;
  /** As the table shows a text, and with all the digits of a number. */
  shown: Shown;
  note: string | undefined;
  /** What is copied: a text with its line breaks, and with its end. */
  copied: string;
}

/** The selected cell with all its digits, or its text. It can be copied. */
function Exact({ session, element, cell }: { session: Session; element: Element; cell: Cell }) {
  const [answer, show] = useState<Answer<Selected>>();
  const [isLost, lose] = useState(false);
  // At once: the next key may be the one that copies.
  useLayoutEffect(() => {
    let isLate = false;
    const asked = askCell(session, element, cell);
    lose(false);
    asked.then((next) => !isLate && show(next));
    async function copy(event: ClipboardEvent) {
      // The user may have selected a text of the page.
      if (getSelection()?.toString()) return;
      event.preventDefault();
      const selected = await asked;
      if (!selected?.ok) return;
      await navigator.clipboard.writeText(selected.value.copied).catch(() => lose(true));
    }
    document.addEventListener('copy', copy);
    return () => {
      isLate = true;
      document.removeEventListener('copy', copy);
    };
  }, [session, element, cell]);

  if (!answer) return null;
  if (!answer.ok) return <span class="status-note">{reasonOf(answer.failure)}</span>;
  const { place, shown, note } = answer.value;
  return (
    <>
      {place} <span class={`is-${shown.state}`}>{shown.text}</span>
      {note && <span class="status-note">{note}</span>}
      {isLost && <span class="status-note">It cannot be copied.</span>}
    </>
  );
}

async function askCell(
  session: Session,
  element: Element,
  cell: Cell
): Promise<Answer<Selected> | undefined> {
  const { row, column } = cell;
  const [whole, columns, rows] = await Promise.all([
    session.ask('cell', element.path, row, column, { sort: null }),
    session.ask('columns', element.path, column, column + 1),
    session.ask('rows', element.path, row, row + 1, column, column + 1, { sort: null }),
  ]);
  if (!whole.ok) return whole;
  if (!columns.ok) return columns;
  if (!rows.ok) return rows;
  const [header] = columns.value;
  const inTable = rows.value[0]?.cells[0];
  if (!header || !inTable) return undefined;
  const exact = mark(whole.value, header);
  return {
    ok: true,
    value: {
      place: session.nameOfCell(element, header, cell),
      // A line break is written `\n`, as R prints it.
      shown: header.isNumber ? exact : mark(inTable, header),
      note: NOTES[exact.state],
      copied: exact.state === 'cut' ? `${exact.text}…` : exact.text,
    },
  };
}
