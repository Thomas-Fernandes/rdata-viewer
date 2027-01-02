import type { Filter, List, Listed } from '@rdata-viewer/engine';
import { useState } from 'preact/hooks';
import { keepAll, type Rows } from './rows';
import { Tick } from './Tick';
import { isKept, simplest, turned } from './ticks';
import { countText, nameOfValue, plural } from './words';

/** More values than these are easier to find by typing. */
const FEW = 10;

interface Props {
  rows: Rows;
  column: number;
  /** The values that contain `found`. */
  list: List;
  found: string;
  missing: number;
  /** What the user types. Its list may not be there yet. */
  find: string;
  onFind(text: string): void;
}

/** One tick for each value. Each change counts at once. */
export function ListFilter({ rows, column, list, found, missing, find, onFind }: Props) {
  const filter = rows.filterOf(column);
  const { test, keepsValues, keepsMissing } = filter;
  const text = test?.kind === 'contains' ? test.text : undefined;
  const [isLong] = useState(text !== undefined || list.total > FEW);
  const [isVague, warn] = useState(false);
  const all = found === '' && list.values.length === list.total ? list.values : undefined;

  function change(next: Partial<Filter>) {
    warn(false);
    rows.filter(simplest({ ...rows.filterOf(column), ...next }, all));
  }
  async function turn(value: Listed['text']) {
    warn(false);
    const kept = text === undefined ? [] : await rows.valuesWith(column, text);
    const now = rows.filterOf(column);
    // Meanwhile, the user may have kept another text.
    if (now.test?.kind === 'contains' && now.test.text !== text) return;
    if (kept) change(turned(now, value, kept));
    else warn(true);
  }
  function keepFound() {
    if (find) {
      change({
        test: { kind: 'contains', text: find },
        keepsValues: true,
        // As `subset()` does, a text leaves out what is missing, until the user wants it back.
        keepsMissing: text !== undefined && keepsMissing,
      });
    } else if (text !== undefined) change(keepAll(column));
  }
  return (
    <>
      <fieldset class="choice" aria-label="Values" onKeyDown={walk}>
        {isLong && <Find find={find} onFind={onFind} onEnter={keepFound} />}
        <div class="choice-values">
          {isLong && !found && (
            <Tick
              isOn={keepsValues && !test}
              isPartial={Boolean(test)}
              count={plural(list.total, 'value')}
              onTurn={() => change({ test: null, keepsValues: Boolean(test) || !keepsValues })}
            >
              All
            </Tick>
          )}
          {find && find !== text && (
            <button type="button" class="choice-keep" onClick={keepFound}>
              <span class="tick-text">Keep all that contain “{find}”</span>
              <span class="tick-count">Enter</span>
            </button>
          )}
          {list.values.map(({ text, count }) => (
            <Tick
              key={text}
              isOn={isKept(filter, text)}
              isFar={isLong}
              count={countText(count)}
              onTurn={() => turn(text)}
            >
              {text || <span class="is-missing">{nameOfValue(text)}</span>}
            </Tick>
          ))}
          <Note list={list} found={found} />
        </div>
      </fieldset>
      {isVague && (
        <p class="menu-part menu-wrong" role="alert">
          Too many values contain “{text}” to tick them one by one.
        </p>
      )}
      <div class="menu-part menu-ticks">
        <Tick
          isOn={keepsMissing}
          count={countText(missing)}
          onTurn={() => change({ keepsMissing: !keepsMissing })}
        >
          Missing
        </Tick>
      </div>
    </>
  );
}

interface FindProps extends Pick<Props, 'find' | 'onFind'> {
  onEnter(): void;
}

function Find({ find, onFind, onEnter }: FindProps) {
  return (
    <div class="menu-part choice-find">
      <input
        class="menu-field"
        type="text"
        autocomplete="off"
        spellcheck={false}
        placeholder="Find a value"
        aria-label="Find a value"
        value={find}
        onInput={({ currentTarget }) => onFind(currentTarget.value)}
        onKeyDown={({ key }) => key === 'Enter' && onEnter()}
      />
    </div>
  );
}

/** What the list does not show. */
function Note({ list: { total, values }, found }: Pick<Props, 'list' | 'found'>) {
  const isCut = values.length < total;
  if (!isCut && !found) return null;
  const most = `The ${countText(values.length)} most frequent`;
  return (
    <p class="choice-note">
      {!isCut && plural(total, 'value')}
      {isCut &&
        (found ? `${most} of ${plural(total, 'value')}` : `${most}. Type to find the others.`)}
    </p>
  );
}

/** The arrows go from a value to the next one: there can be a thousand. */
function walk(event: KeyboardEvent & { currentTarget: HTMLElement }): void {
  const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  if (!step) return;
  event.preventDefault();
  const fields = [...event.currentTarget.querySelectorAll<HTMLElement>('input, button')];
  const at = fields.findIndex((field) => field.matches(':focus'));
  fields[at + step]?.focus();
}
