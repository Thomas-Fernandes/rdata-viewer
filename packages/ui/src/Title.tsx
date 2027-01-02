import type { Header } from './grid/Grid';

const ARROWS = { ascending: 'M5 8.5v-7M2 4.5l3-3 3 3', descending: 'M5 1.5v7M2 5.5l3 3 3-3' };

interface Props {
  /** Nothing until it comes. */
  header: Header | undefined;
  /** Another column has a label: this one keeps its place. */
  hasLabel: boolean;
  onMenu(title: HTMLElement): void;
}

/** What is above a column. */
export function Title({ header, hasLabel, onMenu }: Props) {
  function open(event: MouseEvent & { currentTarget: HTMLElement }) {
    // The rest of the header sorts.
    event.stopPropagation();
    onMenu(event.currentTarget);
  }
  return (
    <>
      <div class="title">
        <div class="title-texts">
          <span class={`title-name is-${header?.name.state}`}>{header?.name.text}</span>
          {header?.sort && (
            <svg class="title-sort" viewBox="0 0 10 10" aria-hidden="true">
              <path d={ARROWS[header.sort]} />
            </svg>
          )}
          <span class={`title-type is-${header?.type.state}`}>{header?.type.text}</span>
        </div>
        {/* The keys are for the grid, which presses this button for Alt+↓. */}
        {header && (
          <button type="button" class="title-menu" tabIndex={-1} aria-label="Menu" onClick={open}>
            <svg viewBox="0 0 10 10" aria-hidden="true">
              <path d="M2 3.5L5 6.5 8 3.5" />
            </svg>
          </button>
        )}
      </div>
      {hasLabel && <div class="title-label">{header?.label?.text}</div>}
    </>
  );
}
