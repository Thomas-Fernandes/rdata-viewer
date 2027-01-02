import type { Element, Failure } from '@rdata-viewer/engine';
import type { ComponentChildren } from 'preact';
import { useCallback, useLayoutEffect, useRef, useState } from 'preact/hooks';
import { Chips } from './Chips';
import { Code } from './Code';
import { Icon } from './Icon';
import { List } from './List';
import { type Actions, FileFailure, Message } from './Message';
import type { Screen, Session } from './session';
import { Table } from './Table';
import { Tree } from './Tree';
import { adviceOf, sizeOf, titleOf } from './words';

export interface FileInfo {
  name: string;
  /** In bytes. */
  size: number;
}

interface Props {
  file: FileInfo;
  /** Nothing while the file is read for the first time. */
  session: Session | undefined;
  failure: Failure | undefined;
  actions: Actions;
}

export function File({ file, session, failure = session?.failure, actions }: Props) {
  const page = useRef<HTMLDivElement>(null);
  /** In a narrow page, the tree is in front of the table, and only when it is asked for. */
  const [isTreeOpen, openTree] = useState(false);
  const closeTree = useCallback(() => openTree(false), []);
  useLayoutEffect(() => {
    if (!isTreeOpen) return;
    const focus = (selector: string) => page.current?.querySelector<HTMLElement>(selector)?.focus();
    focus('.tree-line[tabindex="0"]');
    return () => focus('.path-tree');
  }, [isTreeOpen]);

  if (failure) return <FileFailure failure={failure} actions={actions} />;
  const size = sizeOf(file.size);
  if (!session) {
    return (
      <div class="reading">
        <Message title="Reading the file" text={size}>
          <progress aria-label="Reading the file" />
        </Message>
      </div>
    );
  }
  if (session.roots.length === 0) {
    return <Message title="Nothing inside" text="This file holds no object." />;
  }
  const { current, screen } = session;
  return (
    <div class={`file${isTreeOpen && session.hasTree ? ' is-tree-open' : ''}`} ref={page}>
      {session.hasTree && <Tree session={session} onClose={closeTree} />}
      <main>
        {current && (
          <div class="bar">
            <Path session={session} element={current}>
              {session.hasTree && (
                <button
                  type="button"
                  class="path-tree"
                  aria-label="Objects"
                  aria-expanded={isTreeOpen}
                  onClick={() => openTree(!isTreeOpen)}
                >
                  <Icon shape="list" />
                </button>
              )}
            </Path>
            {screen?.kind === 'table' && screen.element === current && <Chips rows={screen.rows} />}
          </div>
        )}
        {screen && <View session={session} screen={screen} size={size} />}
        {screen?.element !== current && <progress aria-label="Opening" />}
      </main>
    </div>
  );
}

/** Where the element is in the file. */
function Path({
  session,
  element,
  children,
}: {
  session: Session;
  element: Element;
  /** Before it. */
  children: ComponentChildren;
}) {
  return (
    <nav class="path" aria-label="Place in the file">
      {children}
      {session.trail(element).map((around) => (
        <button
          type="button"
          key={around.path}
          aria-current={around === element}
          onClick={() => session.show(around)}
        >
          {session.nameOf(around)}
        </button>
      ))}
      <span class="tag">{element.class[0]}</span>
    </nav>
  );
}

interface ViewProps {
  session: Session;
  screen: Screen;
  size: string;
}

function View({ session, screen, size }: ViewProps) {
  switch (screen.kind) {
    case 'table':
      return <Table key={screen} session={session} rows={screen.rows} size={size} />;
    case 'code':
      // A new version stays at the same place.
      return <Code key={screen.element.path} code={screen.code} size={size} />;
    case 'list':
      return (
        <List key={screen.element.path} session={session} element={screen.element} size={size} />
      );
    case 'nothing':
      return <Message title="Nothing inside" text={screen.element.preview.text} />;
    case 'failure':
      return <Message title={titleOf(screen.failure)} text={adviceOf(screen.failure)} />;
  }
}
