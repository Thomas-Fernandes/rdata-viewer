import type { Answer, Values } from '@rdata-viewer/engine';
import { useId, useLayoutEffect, useState } from 'preact/hooks';
import type { Rows } from './rows';
import { capitalize, reasonOf } from './words';

interface Props {
  rows: Rows;
  column: number;
}

/** What the rows must hold in this column. Each change counts at once. */
export function Filters({ rows, column }: Props) {
  const [values, show] = useState<Answer<Values>>();
  useLayoutEffect(() => {
    rows.valuesOf(column).then(show);
  }, [rows, column]);
  if (!values) return null;
  if (!values.ok) return <p class="menu-part menu-note">{reasonOf(values.failure)}</p>;
  const { known, missing, bounds } = values.value;
  const { test, keepsValues, keepsMissing } = rows.filterOf(column);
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
          <Bound name="from" label="From" most={bounds.from} now={test?.from} wrong={wrong?.from} />
          <Bound name="to" label="To" most={bounds.to} now={test?.to} wrong={wrong?.to} />
        </div>
      )}
      <div class="menu-part menu-ticks">
        <Tick name="values" label="Values" isOn={keepsValues} count={known} />
        <Tick name="missing" label="Missing" isOn={keepsMissing} count={missing} />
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

interface TickProps {
  name: string;
  label: string;
  isOn: boolean;
  /** In the whole column. */
  count: number;
}

function Tick({ name, label, isOn, count }: TickProps) {
  return (
    <label>
      <input name={name} type="checkbox" checked={isOn} />
      {label}
      <span class="menu-count">{count.toLocaleString('en')}</span>
    </label>
  );
}
