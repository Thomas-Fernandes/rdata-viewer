// Builds the module, the JavaScript around it, and the package that runs it.
import { execFileSync } from 'node:child_process';
import { copyFileSync } from 'node:fs';
import { build } from 'esbuild';

const target = 'wasm32-unknown-unknown';
const cargo = (...args) =>
  execFileSync('cargo', args, { cwd: import.meta.dirname, stdio: 'inherit' });

cargo('build', '--locked', '--package=wasm', '--profile=web', `--target=${target}`);
cargo(
  'run',
  '--locked',
  '--package=bindgen',
  `../../target/${target}/web/wasm.wasm`,
  'dist/bindings'
);
copyFileSync('dist/bindings/wasm_bg.wasm', 'dist/module.wasm');

const options = { bundle: true, minify: true, target: 'es2022' };
const worker = await build({ ...options, entryPoints: ['src/worker.ts'], write: false });
await build({
  ...options,
  entryPoints: ['src/index.ts'],
  outdir: 'dist',
  format: 'esm',
  // In the package itself, so that it works wherever it is.
  define: { WORKER: JSON.stringify(worker.outputFiles[0].text) },
});
