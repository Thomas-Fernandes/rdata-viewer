/**
 * A page does not receive a Buffer, which VS Code gives, as bytes. With a view, it
 * receives all the memory behind: what holds something else has to be copied.
 */
export function forPage(bytes: Uint8Array): Uint8Array<ArrayBuffer> {
  const { buffer, length } = bytes;
  const isAlone = buffer instanceof ArrayBuffer && buffer.byteLength === length;
  return isAlone ? new Uint8Array(buffer) : new Uint8Array(bytes);
}
