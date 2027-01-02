import type { Answer, Column } from '@rdata-viewer/engine';
import { useLayoutEffect, useState } from 'preact/hooks';
import { Choice } from './Choice';
import { Menu } from './Menu';
import type { Rows } from './rows';
import { lower } from './ticks';
import { countText, plural, reasonOf, typeOf } from './words';

/** As many as in a list of values. */
const MOST = 1000;

interface Props {
  rows: Rows;
  button: HTMLElement;
  onClose(): void;
}

/** A filter starts with a column: its menu comes next, in the same place. */
export function ColumnChoice({ rows, button, onClose }: Props) {
  const [find, onFind] = useState('');
  const [answer, show] = useState<Answer<Column[]>>();
  useLayoutEffect(() => {
    rows.allColumns().then(show);
  }, [rows]);
  const columns = answer?.ok ? answer.value : [];
  const found = [...columns.entries()].filter(([, { name }]) =>
    lower(name.text).includes(lower(find))
  );
  const open = ([index, column]: [number, Column]) => {
    rows.place.columns.set(index, column);
    rows.openMenu({ column: index, button });
  };
  return (
    <Menu
      button={button}
      title={{ text: 'Filter', state: 'value' }}
      about="by a column"
      news=""
      onClose={onClose}
    >
      <Choice
        name="Columns"
        label="Find a column"
        find={find}
        onFind={onFind}
        onEnter={() => {
          const first = found.find(([, { canFilter }]) => canFilter);
          if (first) open(first);
        }}
      >
        {found.slice(0, MOST).map(([index, column]) => (
          <button
            type="button"
            class="choice-line"
            key={index}
            disabled={!column.canFilter}
            onClick={() => open([index, column])}
          >
            <span class="tick-text">
              <span class={`is-${column.name.state}`}>{column.name.text}</span>
            </span>
            <span class="tick-count">{typeOf(column)}</span>
          </button>
        ))}
        {answer && !answer.ok && <p class="choice-note">{reasonOf(answer.failure)}</p>}
        {(find || found.length > MOST) && (
          <p class="choice-note">
            {found.length > MOST && `The first ${countText(MOST)} of `}
            {plural(found.length, 'column')}
          </p>
        )}
      </Choice>
    </Menu>
  );
}
