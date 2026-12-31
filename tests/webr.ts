import { WebR } from 'webr';

/** The same R that the viewer runs, in Node. */
export async function startR(): Promise<WebR> {
  const webR = new WebR();
  await webR.init();
  return webR;
}

/**
 * R code for an integer64 vector. The bit64 package keeps the 64 bits of each
 * integer in a double, so the bytes are written here without using R. The
 * lowest 64-bit integer stands for NA.
 */
export function integer64(values: (bigint | null)[]): string {
  const bits = BigInt64Array.from(values, (value) => value ?? -(2n ** 63n));
  const bytes = new Uint8Array(bits.buffer).join(', ');
  return `structure(readBin(as.raw(c(${bytes})), "double", ${values.length}, endian = "little"), class = "integer64")`;
}
