import type { Element } from '@rdata-viewer/engine';
import { Refusal } from './Message';
import { Status } from './Status';
import type { Session } from './session';
import { contentOf, dimensions } from './words';

interface Props {
  session: Session;
  element: Element;
  size: string;
}

/** The elements of a list, and of all that is not a table nor code. */
export function List({ session, element, size }: Props) {
  const children = session.children(element);
  return (
    <>
      <div class="list">
        <table>
          <thead>
            <tr>
              <th scope="col">Name</th>
              <th scope="col">Class</th>
              <th scope="col">Size</th>
              <th scope="col">Preview</th>
            </tr>
          </thead>
          <tbody>
            {children.map((child) => (
              <tr key={child.path}>
                <td>
                  <button
                    type="button"
                    class={`list-name is-${child.name.state}`}
                    title={child.name.text}
                    onClick={() => session.show(child)}
                  >
                    {child.name.text}
                  </button>
                </td>
                <td>{child.class[0]}</td>
                <td class="code-font">{dimensions(child)}</td>
                <td class={`code-font is-${child.preview.state}`}>{child.preview.text}</td>
              </tr>
            ))}
          </tbody>
        </table>
        <Refusal failure={session.refusalOf(element)} />
        {session.hasMore(element) && (
          <button type="button" class="more" onClick={() => session.loadMore(element)}>
            Show more
          </button>
        )}
      </div>
      <Status count={contentOf(element, children)} size={size} />
    </>
  );
}
