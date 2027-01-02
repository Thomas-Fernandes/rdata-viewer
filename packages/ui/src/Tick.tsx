import type { ComponentChildren } from 'preact';

interface Props {
  /** In a form. */
  name?: string;
  isOn: boolean;
  /** Neither on nor off. */
  isPartial?: boolean;
  /** Next to what it is about. */
  count: string;
  /** The arrows reach it, and not Tab. */
  isFar?: boolean;
  onTurn?(): void;
  children: ComponentChildren;
}

export function Tick({ name, isOn, isPartial = false, count, isFar, onTurn, children }: Props) {
  return (
    <label class="tick">
      <input
        name={name}
        type="checkbox"
        checked={isOn}
        indeterminate={isPartial}
        tabIndex={isFar ? -1 : 0}
        onChange={onTurn}
      />
      <span class="tick-text">{children}</span>
      <span class="tick-count">{count}</span>
    </label>
  );
}
