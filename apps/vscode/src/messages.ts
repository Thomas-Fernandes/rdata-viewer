import type { FileInfo } from '@rdata-viewer/ui';

export type Bytes = Uint8Array<ArrayBuffer>;

/** A file goes to the page in parts: VS Code does not answer while it passes a message. */
export interface Part {
  type: 'part';
  file: FileInfo;
  /** Where these bytes go in the file. */
  at: number;
  bytes: Bytes;
}

/** From the extension to its page. */
export type Message =
  | { type: 'changed' }
  | { type: 'engine'; wasm: Bytes }
  | Part
  /** VS Code could not read the file. */
  | { type: 'failure'; file: FileInfo; message: string };

/** From the page. It asks for the file, and at the start for the engine too. */
export type Request = 'start' | 'read' | 'openWith';
