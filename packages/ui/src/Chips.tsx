import { Icon } from './Icon';
import { keepAll, type Rows } from './rows';
import { filterText } from './words';

/** The filters of a table. Each one opens the menu of its column. */
export function Chips({ rows }: { rows: Rows }) {
  const { view, columns } = rows.place;
  if (view.filters.length === 0) return null;
  return (
    <div class="chips">
      {view.filters.map((filter) => {
        const column = columns.get(filter.column);
        const name = column && rows.nameOf(column);
        return (
          <div class="chip" key={filter.column}>
            <button
              type="button"
              aria-haspopup="dialog"
              onClick={({ currentTarget: button }) =>
                rows.openMenu({ column: filter.column, button })
              }
            >
              <b class={`chip-name is-${name?.state}`}>{name?.text}</b>{' '}
              <span class="chip-text">{filterText(filter)}</span>
            </button>
            <button
              type="button"
              aria-label={`Remove the filter on ${name?.text}`}
              onClick={() => {
                rows.filter(keepAll(filter.column));
                focusTable();
              }}
            >
              <Icon shape="remove" />
            </button>
          </div>
        );
      })}
      <ClearFilters rows={rows} class="chips-clear" />
    </div>
  );
}

export function ClearFilters({ rows, class: name }: { rows: Rows; class: string }) {
  return (
    <button
      type="button"
      class={name}
      onClick={() => {
        rows.clearFilters();
        focusTable();
      }}
    >
      Clear filters
    </button>
  );
}

/** What had the keys is about to go. */
export function focusTable(): void {
  document.querySelector<HTMLElement>('[role=grid]')?.focus({ preventScroll: true });
}
