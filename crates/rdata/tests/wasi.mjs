// Runs a test program in WebAssembly: node wasi.mjs <program.wasm> [arguments]
import { readFileSync } from 'node:fs';
import { WASI } from 'node:wasi';

const [program, ...args] = process.argv.slice(2);
const fixtures = new URL('../../../fixtures', import.meta.url).pathname;
const wasi = new WASI({
  version: 'preview1',
  args: [program, ...args],
  preopens: { [fixtures]: fixtures },
});
const module = new WebAssembly.Module(readFileSync(program));
process.exitCode = wasi.start(new WebAssembly.Instance(module, wasi.getImportObject()));
