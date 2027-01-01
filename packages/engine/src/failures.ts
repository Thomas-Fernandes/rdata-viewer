import type { Failure } from './contract';

/** No worker runs here. It is not about the file. */
export const NOT_STARTED: Failure = {
  kind: 'notStarted',
  message: 'the reader of R files cannot start: reload the window, or update the application',
};

/** The module had no memory left, or an error that nobody foresaw. */
export const STOPPED: Failure = {
  kind: 'stopped',
  message: 'the file cannot be read: it is too large, or damaged in an unexpected way',
};

export const CLOSED: Failure = { kind: 'closed', message: 'the file is closed' };
