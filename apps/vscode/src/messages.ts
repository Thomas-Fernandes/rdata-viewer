import type { FileInfo } from '@rdata-viewer/ui';

type Bytes = Uint8Array<ArrayBuffer>;

/** From the extension to its page. */
export type Message =
  | { type: 'changed' }
  | { type: 'engine'; wasm: Bytes }
  | { type: 'file'; file: FileInfo; bytes: Bytes }
  /** VS Code could not read the file. */
  | { type: 'failure'; file: FileInfo; message: string };

/** From the page. It asks for the file, and at the start for the engine too. */
export type Request = 'start' | 'read' | 'openWith';
