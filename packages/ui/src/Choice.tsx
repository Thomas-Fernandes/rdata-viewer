import type { ComponentChildren } from 'preact';

interface Props {
  /** What its lines are. */
  name: string;
  /** That of the field. Without it, there is no field. */
  label: string | undefined;
  /** What the user types. */
  find: string;
  onFind(text: string): void;
  onEnter(): void;
  children: ComponentChildren;
}

/** The lines of a menu, with a field that finds some of them. */
export function Choice({ name, label, find, onFind, onEnter, children }: Props) {
  return (
    <fieldset class="choice" aria-label={name} onKeyDown={walk}>
      {label && (
        <div class="menu-part choice-find">
          <input
            class="menu-field"
            type="text"
            autocomplete="off"
            spellcheck={false}
            placeholder={label}
            aria-label={label}
            value={find}
            onInput={({ currentTarget }) => onFind(currentTarget.value)}
            onKeyDown={(event) => {
              if (event.key !== 'Enter') return;
              // Another menu may open, and the same key would press its first button.
              event.preventDefault();
              onEnter();
            }}
          />
        </div>
      )}
      <div class="choice-lines">{children}</div>
    </fieldset>
  );
}

/** The arrows go from a line to the next one: there can be a thousand. */
function walk(event: KeyboardEvent & { currentTarget: HTMLElement }): void {
  const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  if (!step) return;
  event.preventDefault();
  const fields = [...event.currentTarget.querySelectorAll<HTMLElement>('input, button:enabled')];
  const at = fields.findIndex((field) => field.matches(':focus'));
  fields[at + step]?.focus();
}
