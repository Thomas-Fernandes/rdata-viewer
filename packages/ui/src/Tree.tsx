import type { Element } from '@rdata-viewer/engine';
import { Fragment } from 'preact';
import { useMemo } from 'preact/hooks';
import { Icon, shapeOf } from './Icon';
import { Refusal } from './Message';
import type { Session } from './session';
import { dimensions } from './words';

interface Props {
  session: Session;
  /** An element was chosen, or none. */
  onClose(): void;
}

/** The objects of the file, and those inside them. */
export function Tree(props: Props) {
  return (
    <div
      class="tree"
      role="tree"
      aria-label="Objects"
      onKeyDown={(event) => (event.key === 'Escape' ? props.onClose() : move(event))}
    >
      <Lines {...props} elements={props.session.roots} level={1} />
    </div>
  );
}

function Lines({ elements, level, ...props }: Props & { elements: Element[]; level: number }) {
  const { session, onClose } = props;
  const { current, entry } = session;
  return elements.map((element) => {
    const isOpen = session.isOpen(element);
    return (
      <Fragment key={element.path}>
        <Line
          session={session}
          element={element}
          level={level}
          canOpen={session.canOpen(element)}
          isOpen={isOpen}
          isCurrent={element === current}
          isEntry={element === entry}
          onClose={onClose}
        />
        {isOpen && <Lines {...props} elements={session.children(element)} level={level + 1} />}
        {isOpen && <Refusal failure={session.refusalOf(element)} />}
        {isOpen && session.hasMore(element) && (
          <button
            type="button"
            class="tree-line"
            style={{ '--level': level + 1 }}
            onClick={() => session.loadMore(element)}
          >
            Show more
          </button>
        )}
      </Fragment>
    );
  });
}

interface LineProps {
  session: Session;
  element: Element;
  level: number;
  canOpen: boolean;
  isOpen: boolean;
  isCurrent: boolean;
  isEntry: boolean;
  onClose(): void;
}

/** A click changes two lines: the others are not drawn again. */
function Line(props: LineProps) {
  return useMemo(() => <DrawnLine {...props} />, Object.values(props));
}

function DrawnLine(props: LineProps) {
  const { session, element, level, canOpen, isOpen, isCurrent, isEntry, onClose } = props;
  const name = session.nameOf(element);
  function click() {
    // A second click closes it.
    if (canOpen && (isCurrent || !isOpen)) session.toggle(element);
    session.show(element);
    onClose();
  }
  function press(event: KeyboardEvent) {
    if (!canOpen || event.altKey || event.key !== (isOpen ? 'ArrowLeft' : 'ArrowRight')) return;
    event.stopPropagation();
    event.preventDefault();
    session.toggle(element);
  }
  return (
    <button
      type="button"
      class="tree-line"
      role="treeitem"
      style={{ '--level': level }}
      tabIndex={isEntry ? 0 : -1}
      aria-level={level}
      aria-selected={isCurrent}
      aria-expanded={canOpen ? isOpen : undefined}
      onClick={click}
      onKeyDown={press}
    >
      <span class="tree-fold">{canOpen && <Icon shape={isOpen ? 'opened' : 'closed'} />}</span>
      <Icon shape={shapeOf(element)} />
      <span class={`tree-name is-${element.name.state}`} title={name}>
        {name}
      </span>
      <span class="tag">{dimensions(element)}</span>
    </button>
  );
}

/** The keys that go to another line, as in VS Code. */
function move(event: KeyboardEvent & { currentTarget: HTMLElement }): void {
  const lines = [...event.currentTarget.querySelectorAll<HTMLElement>('[role=treeitem]')];
  const at = lines.findIndex((line) => line.matches(':focus'));
  const line = lines[at];
  const to = line && target(event.key, lines, at, line);
  if (!to) return;
  event.preventDefault();
  to.focus();
}

function target(
  key: string,
  lines: HTMLElement[],
  at: number,
  line: HTMLElement
): HTMLElement | undefined {
  const levelOf = (other: HTMLElement) => Number(other.ariaLevel);
  switch (key) {
    case 'ArrowDown':
    case 'ArrowRight':
      return lines[at + 1];
    case 'ArrowUp':
      return lines[at - 1];
    case 'Home':
      return lines[0];
    case 'End':
      return lines.at(-1);
    case 'ArrowLeft':
      return lines
        .slice(0, at)
        .reverse()
        .find((other) => levelOf(other) < levelOf(line));
    default:
      return undefined;
  }
}
