// Opens the extension on a folder, next to the VS Code of the user:
// pnpm --filter rdata-viewer-next start <folder>
import { spawnSync } from 'node:child_process';
import { resolve } from 'node:path';

const folder = resolve(process.env.INIT_CWD ?? '.', process.argv[2] ?? 'fixtures/files/r-4.6');
const options = [
  '--new-window',
  // Two viewers for the same files would be one too many.
  '--disable-extension=Thomas-Fernandes.rdata-viewer',
  `--extensionDevelopmentPath=${import.meta.dirname}`,
  folder,
];
// On Windows, "code" is a script, which only a shell runs.
const isWindows = process.platform === 'win32';
const given = isWindows ? options.map((option) => `"${option}"`) : options;
const { status } = spawnSync('code', given, { stdio: 'inherit', shell: isWindows });
process.exitCode = status ?? 1;
