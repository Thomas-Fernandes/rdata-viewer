// Builds the extension, and its page in one file that loads nothing.
import { createHash } from 'node:crypto';
import { copyFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

const shared = { bundle: true, minify: true, target: ['chrome114', 'firefox115', 'safari17'] };

await build({
  ...shared,
  entryPoints: ['src/extension.ts'],
  outfile: 'dist/extension.js',
  format: 'cjs',
  external: ['vscode', 'node:*'],
});

const { outputFiles } = await build({
  ...shared,
  entryPoints: { script: 'src/page.ts', style: '@rdata-viewer/ui/style.css' },
  outdir: '.',
  write: false,
});
const [script, style] = ['.js', '.css'].map(
  (type) => outputFiles.find(({ path }) => path.endsWith(type)).text
);
const hashOf = (text) => `'sha256-${createHash('sha256').update(text).digest('base64')}'`;
const policy = [
  "default-src 'none'",
  `script-src ${hashOf(script)} 'wasm-unsafe-eval'`,
  `style-src ${hashOf(style)}`,
  'worker-src blob:',
];
writeFileSync(
  'dist/page.html',
  `<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="${policy.join('; ')}">
<title>RData Viewer</title>
<style>${style}</style>
<body><script>${script}</script></body>
</html>
`
);
copyFileSync(
  fileURLToPath(import.meta.resolve('@rdata-viewer/engine/module.wasm')),
  'dist/engine.wasm'
);
