import type { Failure } from './contract';

/** The module had no memory left, or an error that nobody foresaw. */
export const STOPPED: Failure = {
  kind: 'stopped',
  message: 'the file cannot be read: it is too large, or damaged in an unexpected way',
};

export const CLOSED: Failure = { kind: 'closed', message: 'the file is closed' };

/** Whether the module threw this on purpose, and can still be used. */
export function isFailure(error: unknown): error is Failure {
  return typeof error === 'object' && error !== null && 'kind' in error;
}
