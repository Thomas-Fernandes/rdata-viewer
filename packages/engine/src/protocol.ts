import type { Answer, Questions } from './contract';

/** The first message. The worker answers it like a question. */
export interface Start {
  module: WebAssembly.Module;
  file: Uint8Array;
  zone: string;
}

export interface Question {
  name: keyof Questions;
  args: unknown[];
}

/** Answers come in the order of the questions. */
export type Reply = Answer<unknown>;
