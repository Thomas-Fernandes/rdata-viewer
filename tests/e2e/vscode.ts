import { execFile, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdir, readdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { promisify } from 'node:util';
import { downloadAndUnzipVSCode, runVSCodeCommand } from '@vscode/test-electron';
import { type Browser, chromium, type Frame, type Locator, type Page } from 'playwright-core';

// Pinned: a new VS Code must not break an unrelated pull request.
export const build = {
  version: process.env.VSCODE_VERSION || '1.151.1',
  cachePath: join(import.meta.dirname, '../../.vscode-test'),
};

// Leaves the width of the window to the grid.
const SETTINGS = { 'workbench.secondarySideBar.defaultVisibility': 'hidden' };

// Without the variables of a VS Code or a desktop session this may run in.
const env = Object.fromEntries(
  Object.entries(process.env).filter(
    ([name]) => !/^(VSCODE_|ELECTRON_|(WAYLAND_)?DISPLAY$)/.test(name)
  )
);

// On Windows, pnpm and code are scripts, which only a shell runs.
const isWindows = process.platform === 'win32';
const inShell = (path: string) => (isWindows ? `"${path}"` : path);

/** Packages the extension of a folder as users receive it, and installs it in `dir`. */
export async function installExtension(dir: string, extension = '.'): Promise<void> {
  const vsix = join(dir, 'rdata-viewer.vsix');
  const options = { cwd: extension, shell: isWindows };
  await promisify(execFile)('pnpm', ['package', '--out', inShell(vsix)], options);
  await runVSCodeCommand([...profile(dir, 'install'), `--install-extension=${vsix}`], {
    ...build,
    spawn: { env },
  });
}

export interface VSCode {
  page: Page;
  /** Opens one more file, as the command `code` does. */
  open(file: string): Promise<void>;
  close(): Promise<void>;
  /** True once a "multiple default editors" warning has appeared. */
  conflictSeen(): boolean;
}

/** Opens `folder` in a VS Code isolated from the user's own. On Linux, it has no window. */
export async function openVSCode(
  dir: string,
  folder: string,
  timeZone: string,
  options: string[] = []
): Promise<VSCode> {
  const user = `user-${timeZone.replace('/', '-')}`;
  await mkdir(join(dir, user, 'User'), { recursive: true });
  await writeFile(join(dir, user, 'User', 'settings.json'), JSON.stringify(SETTINGS));

  const child = spawn(
    await downloadAndUnzipVSCode(build),
    [
      ...profile(dir, user),
      ...(process.platform === 'linux' ? ['--ozone-platform=headless'] : []),
      '--disable-gpu',
      '--no-sandbox',
      '--remote-debugging-port=0',
      '--disable-workspace-trust',
      '--disable-telemetry',
      '--disable-updates',
      '--skip-welcome',
      '--skip-release-notes',
      ...options,
      folder,
    ],
    { env: { ...env, TZ: timeZone, LC_ALL: 'en_US.UTF-8' }, stdio: 'ignore' }
  );
  const open = async (file: string) => {
    const args = [...profile(dir, user), '--reuse-window', inShell(file)];
    await runVSCodeCommand(args, { ...build, spawn: { env } });
  };
  const exited = once(child, 'exit');
  const close = async () => {
    child.kill();
    await exited;
  };

  try {
    const browser = await connect(join(dir, user, 'DevToolsActivePort'));
    const page = await waitFor('the VS Code window', async () =>
      browser
        .contexts()
        .flatMap((context) => context.pages())
        .find((candidate) => candidate.url().includes('workbench'))
    );
    // High enough for every file of the folder: the Explorer only renders what fits.
    const files = await readdir(folder);
    await page.setViewportSize({ width: 1280, height: 720 + 22 * files.length });

    // A file opened before the extensions are loaded falls back to the text editor.
    await waitFor('the extensions', () =>
      page.evaluate(() => performance.getEntriesByName('code/didLoadExtensions').length > 0)
    );

    // Watched from the start: VS Code hides a notification after a few seconds.
    const conflict = page.getByText('multiple default editors').first();
    let conflictSeen = false;
    conflict.waitFor({ timeout: 0 }).then(
      () => {
        conflictSeen = true;
      },
      () => {} // VS Code was closed
    );
    return { page, open, close, conflictSeen: () => conflictSeen };
  } catch (error) {
    await close();
    throw error;
  }
}

function profile(dir: string, user: string): string[] {
  return [`--extensions-dir=${join(dir, 'extensions')}`, `--user-data-dir=${join(dir, user)}`];
}

/** VS Code writes the debugging port it chose in this file. */
async function connect(portFile: string): Promise<Browser> {
  const port = await waitFor('the debugging port', async () => {
    const content = await readFile(portFile, 'utf8').catch(() => '');
    return content.split('\n')[0];
  });
  return chromium.connectOverCDP(`http://127.0.0.1:${port}`);
}

/** Double-clicks a file in the Explorer and waits until the viewer is done with it. */
export async function openFromExplorer(page: Page, fileName: string): Promise<Frame> {
  for (let attempt = 1; ; attempt++) {
    await page.getByRole('treeitem', { name: fileName, exact: true }).dblclick();
    const viewer = await waitFor(`the viewer of ${fileName}`, () => findViewer(page, fileName));
    await settled(viewer);

    // The viewer downloads webR and Perspective: a network failure is not a bug.
    const { error } = await screen(viewer);
    if (!error?.startsWith('Failed to initialize') || attempt === 3) return viewer;
    console.warn(`Opening ${fileName} again: ${error}`);
    await closeTab(page, fileName);
  }
}

export async function closeTab(page: Page, fileName: string): Promise<void> {
  await page.getByRole('tab', { name: fileName }).click({ button: 'middle' });
}

/** The viewer that shows the file, or that failed before it could ask for it. */
async function findViewer(page: Page, fileName: string): Promise<Frame | undefined> {
  for (const frame of page.frames()) {
    try {
      const title = await frame.locator('#fileName').textContent({ timeout: 100 });
      const failed = title === 'Loading...' && (await frame.locator('#errorText').isVisible());
      if (title === fileName || failed) return frame;
    } catch {
      // Not a viewer, or a frame that VS Code has just replaced.
    }
  }
  return undefined;
}

export async function selectObject(viewer: Frame, name: string): Promise<void> {
  await viewer.getByLabel('Object:').selectOption(name);
  await settled(viewer);
}

async function settled(viewer: Frame): Promise<void> {
  await viewer.locator('#loadingOverlay').waitFor({ state: 'hidden', timeout: 60_000 });
}

/** What the user reads. The error and the rows are null when they are not visible. */
export async function screen(viewer: Frame) {
  const status = await viewer.locator('.toolbar .status').textContent();
  const error = viewer.locator('#errorText');
  const grid = viewer.locator('perspective-viewer-datagrid');
  return {
    status,
    error: (await error.isVisible()) ? await error.textContent() : null,
    rows: (await grid.isVisible()) ? await cells(grid) : null,
  };
}

async function cells(grid: Locator): Promise<string[][]> {
  const rows = await grid.locator('tr').all();
  const texts = await Promise.all(rows.map((row) => row.locator('th, td').allTextContents()));
  return texts.map((row) => row.map((text) => text.trim()));
}

async function waitFor<T>(what: string, find: () => Promise<T | undefined>): Promise<T> {
  const deadline = Date.now() + 60_000;
  while (Date.now() < deadline) {
    const found = await find();
    if (found) return found;
    await sleep(200);
  }
  throw new Error(`Timed out waiting for ${what}`);
}
