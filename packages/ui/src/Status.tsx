import type { ComponentChildren } from 'preact';

interface Props {
  count: string;
  size: string;
  /** What is selected. */
  children?: ComponentChildren;
}

/** The line at the bottom. */
export function Status({ count, size, children }: Props) {
  return (
    <footer class="status">
      <span class="status-count">{count}</span>
      <output class="status-main">{children}</output>
      <span class="status-size">{size}</span>
    </footer>
  );
}
