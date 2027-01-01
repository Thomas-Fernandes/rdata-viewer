import type { Failure } from '@rdata-viewer/engine';
import type { ComponentChildren } from 'preact';
import { Icon } from './Icon';
import { adviceOf, reasonOf, titleOf } from './words';

interface Props {
  title: string;
  text: string;
  children?: ComponentChildren;
}

/** In the place of what cannot be shown. */
export function Message({ title, text, children }: Props) {
  return (
    <div class="message" role="status">
      <h1>{title}</h1>
      <p>{text}</p>
      {children}
    </div>
  );
}

/** Next to what can be shown. */
export function Notice({ children }: { children: ComponentChildren }) {
  return (
    <div class="notice" role="status">
      <Icon shape="warning" />
      {children}
    </div>
  );
}

/** Why something is not there. */
export function Refusal({ failure }: { failure: Failure | undefined }) {
  return failure && <Notice>{reasonOf(failure)}</Notice>;
}

/** What the user can do with a file that cannot be read. */
export interface Actions {
  /** Reads the file again. */
  tryAgain(): void;
  /** Lets the user choose another program. */
  openWith?(): void;
}

export function FileFailure({ failure, actions }: { failure: Failure; actions: Actions }) {
  const isOther = failure.kind === 'notR' && actions.openWith;
  return (
    <Message title={titleOf(failure)} text={adviceOf(failure)}>
      <button type="button" class="primary" onClick={isOther || actions.tryAgain}>
        {isOther ? 'Open With…' : 'Try Again'}
      </button>
    </Message>
  );
}
