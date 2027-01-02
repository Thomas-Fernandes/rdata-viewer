import type { Column } from '@rdata-viewer/engine';
import type { ComponentChildren } from 'preact';
import { Filters } from './Filters';
import { Menu } from './Menu';
import type { Rows } from './rows';

const ORDERS = [
  ['ascending', 'Ascending'],
  ['descending', 'Descending'],
] as const;

interface Props {
  rows: Rows;
  column: number;
  /** The one that opened it. */
  button: HTMLElement;
  onClose(): void;
}

/** What can be done with a column. */
export function ColumnMenu({ rows, column: index, button, onClose }: Props) {
  const column = rows.place.columns.get(index);
  if (!column) return null;
  const [type = column.typeOf] = column.class;
  const note = noteOf(column);
  return (
    <Menu
      button={button}
      title={rows.nameOf(column)}
      about={type}
      news={rows.refusal ?? rows.news}
      onClose={onClose}
    >
      <div class="menu-part">
        {column.canSort && <Orders rows={rows} column={index} />}
        {note && <p class="menu-note">{note}</p>}
      </div>
      {column.canFilter && <Filters rows={rows} column={index} />}
    </Menu>
  );
}

/** A second click gives back the order of the file. */
function Orders({ rows, column }: Pick<Props, 'rows' | 'column'>) {
  const now = rows.orderOf(column);
  return (
    <div class="menu-orders">
      {ORDERS.map(([order, name]) => (
        <button
          type="button"
          key={order}
          aria-pressed={order === now}
          onClick={() => rows.sort(column, order === now ? undefined : order)}
        >
          {name}
        </button>
      ))}
    </div>
  );
}

/** How texts are sorted, or why there is nothing to sort. */
function noteOf({ class: [first], typeOf, canSort }: Column): ComponentChildren {
  if (canSort) {
    return (
      typeOf === 'character' && (
        <>
          Capitals first, accents last, as <code>arrange()</code> in R
        </>
      )
    );
  }
  if (first === 'list') return 'R cannot sort a list, nor compare its elements.';
  return 'This column cannot be sorted here.';
}
