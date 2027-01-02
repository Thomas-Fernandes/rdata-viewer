import type { Shown } from '@rdata-viewer/engine';
import type { ComponentChildren } from 'preact';
import { useId, useLayoutEffect, useRef, useState } from 'preact/hooks';

const WIDTH = 284;
/** Between the menu and the sides of the page. */
const MARGIN = 4;

type MenuEvent<Kind> = Kind & { currentTarget: HTMLElement };

interface Props {
  /** It opens under the header that holds this button. */
  button: HTMLElement;
  title: Shown;
  /** Next to the title. */
  about: string;
  /** For screen readers, which cannot reach the page behind the menu. */
  news: string;
  children: ComponentChildren;
  onClose(): void;
}

/** It is in front of the page, which waits. */
export function Menu({ button, title, about, news, children, onClose }: Props) {
  const id = useId();
  const dialog = useRef<HTMLDialogElement>(null);
  const [place] = useState(() => placeUnder(button));
  useLayoutEffect(() => {
    const close = () => dialog.current?.close();
    // The browser gives the keys back to it at the end: for the grid, to its selected cell.
    (button.closest<HTMLElement>('[role=grid]') ?? button).focus({ preventScroll: true });
    dialog.current?.showModal();
    addEventListener('resize', close);
    return () => removeEventListener('resize', close);
  }, [button]);
  return (
    <dialog
      class="menu"
      ref={dialog}
      aria-labelledby={id}
      style={place}
      onClose={onClose}
      onKeyDown={keepTab}
      onMouseDown={(event) => {
        if (isInside(event)) return;
        // The browser would take the keys away.
        event.preventDefault();
        event.currentTarget.close();
      }}
    >
      <p class="unseen" role="status">
        {news}
      </p>
      <p class="menu-title">
        <b class={`menu-name is-${title.state}`} id={id}>
          {title.text}
        </b>{' '}
        {about}
      </p>
      {children}
    </dialog>
  );
}

function placeUnder(button: HTMLElement) {
  const header = button.closest('[role=columnheader]') ?? button;
  const { left, bottom } = header.getBoundingClientRect();
  const most = document.documentElement.clientWidth - WIDTH - MARGIN;
  return { '--left': `${Math.max(MARGIN, Math.min(left, most))}px`, '--top': `${bottom}px` };
}

/** All that is around the menu counts as the dialog itself, and so does its scrollbar. */
function isInside({ clientX: x, clientY: y, currentTarget }: MenuEvent<MouseEvent>): boolean {
  const { left, right, top, bottom } = currentTarget.getBoundingClientRect();
  return x >= left && x < right && y >= top && y < bottom;
}

/** After the last button comes the first one: the rest of the page waits. */
function keepTab(event: MenuEvent<KeyboardEvent>): void {
  if (event.key !== 'Tab') return;
  const { shiftKey, currentTarget } = event;
  const fields = [...currentTarget.querySelectorAll<HTMLElement>('button:enabled, input')];
  const at = fields.findIndex((field) => field.matches(':focus'));
  // Without any of them, the menu itself has the keys.
  if (at >= 0 && at !== (shiftKey ? 0 : fields.length - 1)) return;
  event.preventDefault();
  fields.at(shiftKey ? -1 : 0)?.focus();
}
