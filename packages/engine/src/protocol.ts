import type { Answer, Questions } from './contract';

/** The first message. The worker answers it like a question. */
export interface Start {
  module: WebAssembly.Module;
  /** All of its buffer, which is emptied once the module has read everything. */
  file: Uint8Array<ArrayBuffer>;
  zone: string;
}

export interface Question {
  name: keyof Questions;
  args: unknown[];
}

/** Answers come in the order of the questions. */
export type Reply = Answer<unknown>;
