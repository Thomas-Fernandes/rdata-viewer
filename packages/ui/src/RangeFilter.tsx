import type { Values } from '@rdata-viewer/engine';
import { useId } from 'preact/hooks';
import type { Rows } from './rows';
import { Tick } from './Tick';
import { capitalize, countText } from './words';

interface Props {
  rows: Rows;
  column: number;
  values: Values;
}

/** Bounds, if the column has some, and ticks. Each change counts at once. */
export function RangeFilter({ rows, column, values: { known, missing, bounds } }: Props) {
  const { test, keepsValues, keepsMissing } = rows.filterOf(column);
  const now = test?.kind === 'range' ? test : undefined;
  const wrong = rows.wrong?.column === column ? rows.wrong : undefined;
  const length = Math.max(bounds?.from?.length ?? 0, bounds?.to?.length ?? 0);

  function change({ currentTarget, target }: Event & { currentTarget: HTMLFormElement }) {
    const form = new FormData(currentTarget);
    const textOf = (name: string) => String(form.get(name) ?? '').trim() || null;
    const [from, to] = [textOf('from'), textOf('to')];
    const next = from === null && to === null ? null : ({ kind: 'range', from, to } as const);
    const isBound = target instanceof HTMLInputElement && target.type === 'text';
    // As `subset()` does, bounds leave out what is missing, until the user wants it back.
    const isNew = isBound && (next === null) !== (test === null);
    rows.filter({
      column,
      test: next,
      keepsValues: isBound || form.has('values'),
      keepsMissing: isNew ? next === null : form.has('missing'),
    });
  }
  return (
    <form onChange={change}>
      {bounds && (
        <div class="menu-part menu-bounds" style={{ '--length': length }}>
          <Bound name="from" label="From" most={bounds.from} now={now?.from} wrong={wrong?.from} />
          <Bound name="to" label="To" most={bounds.to} now={now?.to} wrong={wrong?.to} />
        </div>
      )}
      <div class="menu-part menu-ticks">
        <Tick name="values" isOn={keepsValues} count={countText(known)}>
          Values
        </Tick>
        <Tick name="missing" isOn={keepsMissing} count={countText(missing)}>
          Missing
        </Tick>
      </div>
    </form>
  );
}

interface BoundProps {
  name: string;
  label: string;
  /** In the whole column. */
  most: string | null;
  now: string | null | undefined;
  /** Why it cannot be read. */
  wrong: string | null | undefined;
}

function Bound({ name, label, most, now, wrong }: BoundProps) {
  const id = useId();
  return (
    <>
      <label>
        {label}
        <input
          class="menu-field"
          name={name}
          type="text"
          autocomplete="off"
          spellcheck={false}
          placeholder={most ?? ''}
          defaultValue={now ?? ''}
          aria-invalid={Boolean(wrong)}
          aria-describedby={wrong ? id : undefined}
        />
      </label>
      {wrong && (
        <p class="menu-wrong" id={id} role="alert">
          {capitalize(wrong)}
        </p>
      )}
    </>
  );
}
