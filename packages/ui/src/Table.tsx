import type { Answer, Element, Shown, View } from '@rdata-viewer/engine';
import { useLayoutEffect, useState } from 'preact/hooks';
import { ClearFilters, focusTable } from './Chips';
import { ColumnChoice } from './ColumnChoice';
import { ColumnMenu } from './ColumnMenu';
import { type Cell, Grid } from './grid/Grid';
import { Notice } from './Message';
import { mark, type Opened, type Rows } from './rows';
import { Status } from './Status';
import type { Session } from './session';
import { Title } from './Title';
import { adviceOf, countOf, reasonOf } from './words';

interface Props {
  session: Session;
  rows: Rows;
  size: string;
}

/** To show another table, give it another `key`. */
export function Table({ session, rows, size }: Props) {
  const [, redraw] = useState({});
  const { element, table, place, menu, failure, refusal } = rows;
  const { rowTitle, columnTitle } = table;
  const corner = [rowTitle, columnTitle].map((title) => title?.text).filter(Boolean);
  return (
    <>
      {failure && <Notice>These cells cannot be shown. {adviceOf(failure)}</Notice>}
      {refusal && <Notice>{refusal}</Notice>}
      {place.hasLost && <Notice>Some filters are gone: they no longer fit this file.</Notice>}
      {rows.hasUnreadable && !failure && (
        <Notice>Some text cannot be read yet. Those cells are marked.</Notice>
      )}
      {rows.isLate && <progress aria-label="Finding the rows" />}
      <Grid
        source={rows.source}
        place={place}
        label={session.nameOf(element)}
        corner={corner.join(' / ')}
        onSelect={() => {
          // Only one thing is selected, and can be copied.
          getSelection()?.removeAllRanges();
          redraw({});
        }}
        onSort={(column) => rows.turn(column)}
        drawHeader={(header, column, hasLabel) => (
          <Title
            header={header}
            hasLabel={hasLabel}
            onMenu={(button) => rows.openMenu({ column, button })}
          />
        )}
      />
      {place.rows === 0 && place.view.filters.length > 0 && (
        <div class="empty">
          No row matches these filters.
          <ClearFilters rows={rows} class="primary" />
        </div>
      )}
      {menu && <TableMenu key={menu} menu={menu} rows={rows} />}
      <Status count={countOf(element, table, place.rows)} size={size}>
        {place.cell && (
          <Exact session={session} element={element} cell={place.cell} view={place.view} />
        )}
      </Status>
      <p class="unseen" role="status">
        {rows.news}
      </p>
    </>
  );
}

function TableMenu({ menu, rows }: { menu: Opened; rows: Rows }) {
  const { column, button } = menu;
  const close = () => {
    // The chip that opened it may be gone.
    if (!button.isConnected) focusTable();
    rows.closeMenu(menu);
  };
  if (column === undefined) return <ColumnChoice rows={rows} button={button} onClose={close} />;
  return <ColumnMenu rows={rows} column={column} button={button} onClose={close} />;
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

interface ExactProps {
  session: Session;
  element: Element;
  cell: Cell;
  view: View;
}

/** The selected cell with all its digits, or its text. It can be copied. */
function Exact({ session, element, cell, view }: ExactProps) {
  const [answer, show] = useState<Answer<Selected>>();
  const [isLost, lose] = useState(false);
  // At once: the next key may be the one that copies.
  useLayoutEffect(() => {
    let isLate = false;
    const asked = askCell({ session, element, cell, view });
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
  }, [session, element, cell, view]);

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

async function askCell(props: ExactProps): Promise<Answer<Selected> | undefined> {
  const { session, element, view } = props;
  const { row, column } = props.cell;
  const [whole, columns, rows] = await Promise.all([
    session.ask('cell', element.path, row, column, view),
    session.ask('columns', element.path, column, column + 1),
    session.ask('rows', element.path, row, row + 1, column, column + 1, view),
  ]);
  if (!whole.ok) return whole;
  if (!columns.ok) return columns;
  if (!rows.ok) return rows;
  const [header] = columns.value;
  const [line] = rows.value;
  const inTable = line?.cells[0];
  if (!header || !inTable) return undefined;
  const exact = mark(whole.value, header);
  return {
    ok: true,
    value: {
      place: session.nameOfCell(element, header, { row: line.row, column }),
      // A line break is written `\n`, as R prints it.
      shown: header.isNumber ? exact : mark(inTable, header),
      note: NOTES[exact.state],
      copied: exact.state === 'cut' ? `${exact.text}…` : exact.text,
    },
  };
}
