import {
  mkdir,
  mkdtemp,
  readdir,
  readFile,
  realpath,
  rename,
  rm,
  symlink,
  unlink,
  writeFile,
} from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterAll, afterEach, beforeAll, expect, test } from 'vitest';
import { fixture, longTable, valid } from '../../../packages/engine/tests/files';
import { cell, findProblems, findSelected, SIZES, status } from '../../../packages/ui/tests/look';
import { build, installExtension, openVSCode, type VSCode } from '../../../tests/e2e/vscode';
import { closeAll, openFile, tabs, waitForViewer } from './viewer';

const FILES = {
  'all.rds': valid('container-v3-xdr-gzip.rds'),
  'both [1].RData': valid('container-v3-xdr-gzip.RData'),
  'bytes.rds': valid('strings-latin1-session-v2.rds'),
  'cut.rds': fixture('hostile/truncated-gzip.rds'),
  'été à la mer.rds': valid('data-frame.rds'),
  'function.rda': valid('function-source.rds'),
  'long.rds': longTable(60_000),
  'longer.rds': longTable(200_000),
  'not-r.rds': fixture('hostile/not-r.rds'),
  'people.rds': valid('data-frame.rds'),
  'script.R': new Uint8Array(),
};

let dir: string;
let files: string;
let vscode: VSCode;
const requests: string[] = [];

beforeAll(async () => {
  // Windows gives a short name to this folder.
  dir = await mkdtemp(join(await realpath(tmpdir()), 'rdv-'));
  files = join(dir, 'my données');
  await mkdir(join(files, '.vscode'), { recursive: true });
  for (const [name, bytes] of Object.entries(FILES)) await writeFile(join(files, name), bytes);
  await installExtension(dir, `${import.meta.dirname}/..`);
  // Nothing has an address: the network is off.
  const offline = ['--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1'];
  vscode = await openVSCode(dir, files, 'Europe/Paris', offline);
  vscode.page.on('request', (request) => {
    if (request.frame() !== vscode.page.mainFrame()) requests.push(request.url());
  });
});
afterAll(async () => {
  await vscode?.close();
  await rm(dir, { recursive: true, force: true, maxRetries: 5 });
});
const shoot = (name: string) =>
  vscode.page.screenshot({
    path: `${build.cachePath}/screenshots/${process.platform}/${name.replace(/[^\w-]+/g, '-')}.png`,
  });
// To look at each system.
afterEach(async ({ task }) => {
  await shoot(task.name);
});

const open = (name: string | RegExp, clicks?: number) => openFile(vscode.page, name, clicks);

test('a table', async () => {
  const viewer = await open('people.rds');
  await cell(viewer, 'Ana').click();
  await expect.poll(() => status(viewer)).toMatch(/^3 rows · \d columns\s+name\[1\] Ana/);
  await viewer.page().keyboard.press('ArrowRight');
  await expect.poll(() => status(viewer)).toContain('age[1] 31');
});

test('a sorted table', async () => {
  const viewer = await open('long.rds');
  const header = viewer.getByRole('columnheader', { name: /^half / });
  await header.click();
  await header.click();
  await cell(viewer, '60000').waitFor();
  expect(await header.getAttribute('aria-sort')).toBe('descending');
});

test('the menu of a column', async () => {
  const viewer = await open('people.rds');
  const { keyboard } = viewer.page();
  await cell(viewer, '31').click();
  await keyboard.press('Alt+ArrowDown');
  await viewer.getByRole('dialog', { name: 'age' }).waitFor();
  await keyboard.press('Escape');
  await keyboard.press('ArrowLeft');
  await expect.poll(() => status(viewer)).toContain('name[1] Ana');
  await keyboard.press('ArrowRight');
  await keyboard.press('Alt+ArrowDown');
  await keyboard.press('Enter');
  await viewer.locator('[aria-sort=ascending]').waitFor();
});

test('a filtered table', async () => {
  const viewer = await open('people.rds');
  const { keyboard } = viewer.page();
  await cell(viewer, '31').click();
  await keyboard.press('Alt+ArrowDown');
  await viewer.getByLabel('From', { exact: true }).click();
  await keyboard.type('40');
  await keyboard.press('Enter');
  await viewer.getByRole('button', { name: 'age ≥ 40' }).waitFor();
  await expect.poll(() => status(viewer)).toContain('1 of 3 rows');
  await keyboard.press('Escape');
});

test('the columns to filter', async () => {
  const viewer = await open('people.rds');
  const { keyboard } = viewer.page();
  await viewer.getByRole('button', { name: 'Filter', exact: true }).click();
  await keyboard.type('ag');
  await viewer.getByText('1 column', { exact: true }).waitFor();
  await keyboard.press('Enter');
  await viewer.getByRole('dialog', { name: 'age', exact: true }).waitFor();
  await keyboard.press('Escape');
  await keyboard.press('Enter');
  await viewer.getByRole('button', { name: 'size dbl' }).waitFor();
});

test('the values of a column', async () => {
  const viewer = await open('people.rds');
  await cell(viewer, 'Bo').click();
  await viewer.page().keyboard.press('Alt+ArrowDown');
  await viewer.getByRole('checkbox', { name: 'Bo' }).click();
  await viewer.getByRole('button', { name: 'name all but Bo', exact: true }).waitFor();
  await expect.poll(() => status(viewer)).toContain('2 of 3 rows');
});

test('a file in several parts', async () => {
  const viewer = await open('longer.rds');
  await cell(viewer, '7').click();
  await viewer.page().keyboard.press('ControlOrMeta+ArrowDown');
  await expect.poll(() => status(viewer)).toContain('n[200000] 200000');
});

test('several objects', async () => {
  const viewer = await open('both [1].RData');
  await viewer.getByRole('treeitem', { name: 'people' }).click();
  await cell(viewer, 'Zoë').waitFor();
  expect(await viewer.getByRole('treeitem').count()).toBe(2);
});

test('a list', async () => {
  const viewer = await open('all.rds');
  await viewer.getByRole('button', { name: 'people' }).click();
  await cell(viewer, 'Zoë').waitFor();
});

test('a function', async () => {
  const viewer = await open('function.rda');
  expect(await viewer.locator('.code').innerText()).toContain('function');
});

test('an encoding that is not known', async () => {
  const viewer = await open('bytes.rds');
  await viewer.locator('.notice').waitFor();
  await cell(viewer, 'caf\\xe9').waitFor();
});

test('a cut file', async () => {
  const viewer = await open('cut.rds');
  expect(await viewer.getByRole('heading').innerText()).toBe('This file is incomplete');
  // It is whole now.
  await writeFile(join(files, 'cut.rds'), FILES['people.rds']);
  await viewer.getByRole('button', { name: 'Try Again' }).click();
  await cell(viewer, 'Ana').waitFor();
});

test('a file that is not there any more', async () => {
  const path = join(files, 'cut.rds');
  await writeFile(path, FILES['cut.rds']);
  const viewer = await open('cut.rds');
  await unlink(path);
  await viewer.getByRole('button', { name: 'Try Again' }).click();
  await viewer.getByRole('heading', { name: 'This file cannot be read', exact: true }).waitFor();
  // It is back, too late for VS Code to say that it has only changed.
  await vscode.page.waitForTimeout(1_000);
  await writeFile(join(dir, 'back.rds'), FILES['people.rds']);
  await rename(join(dir, 'back.rds'), path);
  await cell(viewer, 'Ana').waitFor();
});

test('a file that is not an R file', async () => {
  const viewer = await open('not-r.rds');
  expect(await viewer.getByRole('heading').innerText()).toBe('This is not an R file');
  await viewer.getByRole('button', { name: 'Open With…' }).click();
  await vscode.page.getByRole('option', { name: /Text Editor/ }).waitFor();
  await vscode.page.keyboard.press('Escape');
});

test('a file that changes', async () => {
  const viewer = await open('long.rds');
  await cell(viewer, '7').click();
  await viewer.page().keyboard.press('ControlOrMeta+ArrowDown');
  await expect.poll(() => status(viewer)).toContain('n[60000] 60000');
  await writeFile(join(files, 'long.rds'), longTable(70_000));
  await expect.poll(() => status(viewer)).toContain('70,000 rows');
  await expect.poll(() => status(viewer)).toContain('n[60000] 60000');
  // The keys still work.
  await viewer.page().keyboard.press('ArrowDown');
  await expect.poll(() => status(viewer)).toContain('n[60001] 60001');

  // Many programs write another file, and give it this name.
  await writeFile(join(dir, 'new.rds'), longTable(80_000));
  await rename(join(dir, 'new.rds'), join(files, 'long.rds'));
  await expect.poll(() => status(viewer)).toContain('80,000 rows');
  await expect.poll(() => status(viewer)).toContain('n[60001] 60001');
});

test.each([
  ['a file', 'link.rds', 'real.rds', 'link.rds'],
  ['a folder', 'folder', '.', 'folder'],
])('a link to %s that changes', async (_, link, target, item) => {
  const outside = join(dir, 'outside');
  await mkdir(outside, { recursive: true });
  await writeFile(join(outside, 'real.rds'), longTable(100));
  await symlink(join(outside, target), join(files, link), target === '.' ? 'dir' : 'file');
  const { page } = vscode;
  await page.getByRole('treeitem', { name: item, exact: true }).waitFor();
  if (target === '.') await page.getByRole('treeitem', { name: item, exact: true }).click();
  const viewer = await open(target === '.' ? 'real.rds' : item);
  for (const rows of [200, 300]) {
    await writeFile(join(outside, 'real.rds'), longTable(rows));
    await expect.poll(() => status(viewer)).toContain(`${rows} rows`);
  }
  // The same link, to another file.
  if (target !== '.') {
    await writeFile(join(outside, 'other.rds'), longTable(400));
    await symlink(join(outside, 'other.rds'), join(dir, 'new link'), 'file');
    await rename(join(dir, 'new link'), join(files, link));
    await expect.poll(() => status(viewer)).toContain('400 rows');
    await writeFile(join(outside, 'other.rds'), longTable(500));
    await expect.poll(() => status(viewer)).toContain('500 rows');
  }
  await unlink(join(files, link));
});

// Linux has two files there.
test.skipIf(process.platform === 'linux')('a name in another case', async () => {
  await writeFile(join(files, 'long.rds'), longTable(100));
  await closeAll(vscode.page);
  await vscode.open(join(files, 'LONG.RDS'));
  const viewer = await waitForViewer(vscode.page);
  expect(await status(viewer)).toContain('100 rows');
  await writeFile(join(files, 'long.rds'), longTable(200));
  await expect.poll(() => status(viewer)).toContain('200 rows');
});

test('a name with its accents apart', async () => {
  const path = join(files, 'e\u0301crit.rds');
  await writeFile(path, longTable(100));
  // macOS puts them together.
  const viewer = await open(/^(é|e\u0301)crit\.rds$/);
  await writeFile(path, longTable(200));
  await expect.poll(() => status(viewer)).toContain('200 rows');
});

test('the keys stay where they were', async () => {
  const { page } = vscode;
  const item = (name: string) => page.getByRole('treeitem', { name, exact: true });
  await open('people.rds', 1);
  await page.keyboard.press('ArrowUp');
  await expect.poll(() => item('not-r.rds').getAttribute('class')).toContain('focused');

  // A script next to the viewer.
  const viewer = await open('long.rds');
  await item('script.R').dblclick();
  await expect.poll(() => tabs(page).count()).toBe(2);
  await page.keyboard.press(
    process.platform === 'darwin' ? 'Control+Meta+ArrowRight' : 'Control+Alt+ArrowRight'
  );
  await viewer.locator('.status').waitFor();
  await page.keyboard.type('a <- 1');
  await writeFile(join(files, 'long.rds'), longTable(90_000));
  await expect.poll(() => status(viewer)).toContain('90,000 rows');
  await page.keyboard.type(' + 2');
  await page.keyboard.press('ControlOrMeta+s');
  await expect.poll(() => readFile(join(files, 'script.R'), 'utf8')).toBe('a <- 1 + 2');

  // They are for the table as soon as its editor is chosen.
  await tabs(page).first().click();
  const focused = () => viewer.evaluate(() => document.activeElement?.getAttribute('role'));
  await expect.poll(focused).toBe('grid');
  await page.keyboard.press('ArrowDown');
  await expect.poll(() => status(viewer)).toContain('n[1] 1');
});

test('a tab keeps its place when it is hidden', async () => {
  const viewer = await open('people.rds');
  await cell(viewer, 'Bo').click();
  const { page } = vscode;
  await page.getByRole('treeitem', { name: 'function.rda', exact: true }).dblclick();
  await expect.poll(() => tabs(page).count()).toBe(2);
  await page.locator('.tabs-container .tab.active', { hasText: 'function.rda' }).waitFor();
  await tabs(page).last().click({ button: 'middle' });
  await expect.poll(() => status(viewer)).toContain('name[2] Bo');
});

test('copy', async () => {
  const viewer = await open('people.rds');
  await cell(viewer, 'Ana').click();
  await viewer.page().keyboard.press('ArrowDown');
  await viewer.page().keyboard.press('ControlOrMeta+c');
  await expect.poll(() => viewer.evaluate(() => navigator.clipboard.readText())).toBe('Bo');
});

test.each([
  ['Default Dark Modern', 'dark', 'rgb(31, 31, 31)'],
  ['Default Light Modern', 'light', 'rgb(255, 255, 255)'],
  ['Default High Contrast', 'dark', 'rgb(0, 0, 0)'],
  ['Default High Contrast Light', 'light', 'rgb(255, 255, 255)'],
])('the theme %s', async (theme, scheme, background) => {
  const viewer = await open('people.rds');
  const settings = JSON.stringify({ 'workbench.colorTheme': theme });
  await writeFile(join(files, '.vscode', 'settings.json'), settings);
  const shown = () =>
    viewer.evaluate(() => {
      const { colorScheme, backgroundColor } = getComputedStyle(document.body);
      return [colorScheme, backgroundColor];
    });
  await expect.poll(shown).toEqual([scheme, background]);
});

test('a name with accents and spaces', async () => {
  const viewer = await open('été à la mer.rds');
  await cell(viewer, 'Ana').waitFor();
  expect(await viewer.locator('.path').innerText()).toMatch(/^été à la mer\s/);
});

test('an engine that is not there', async () => {
  const names = await readdir(join(dir, 'extensions'));
  const extension = names.find((name) => name.includes('rdata-viewer')) ?? '';
  const engine = join(dir, 'extensions', extension, 'dist', 'engine.wasm');
  await rename(engine, `${engine}.away`);
  const viewer = await open('people.rds');
  await rename(`${engine}.away`, engine);
  expect(await viewer.getByRole('heading').innerText()).toBe('R files cannot be read here');
  await viewer.getByRole('button', { name: 'Try Again' }).click();
  await cell(viewer, 'Ana').waitFor();
});

test('every size of editor, and every zoom', async () => {
  const { page } = vscode;
  const viewer = await open('both [1].RData');
  await viewer.getByRole('treeitem', { name: 'people' }).click();
  const sizeOf = () => viewer.evaluate(() => ({ width: innerWidth, height: innerHeight }));
  const before = await sizeOf();
  await page.keyboard.press('ControlOrMeta+b');
  const window = page.viewportSize() ?? before;
  // What is around the editor.
  await expect.poll(async () => (await sizeOf()).width).toBeGreaterThan(before.width);
  const inner = await sizeOf();
  const around = { width: window.width - inner.width, height: window.height - inner.height };

  await page.keyboard.press('ControlOrMeta+-');
  await page.keyboard.press('ControlOrMeta+-');
  for (const zoom of [-2, 0, 2, 4]) {
    const ratio = 1.2 ** zoom;
    await expect.poll(() => viewer.evaluate(() => devicePixelRatio)).toBeCloseTo(ratio, 2);
    for (const { width, height } of SIZES) {
      await page.setViewportSize({
        width: Math.round((width + around.width) * ratio),
        height: Math.round((height + around.height) * ratio),
      });
      await expect.poll(async () => Math.abs((await sizeOf()).width - width)).toBeLessThan(3);
      // The table knows its new size in the next image.
      await viewer.evaluate(
        () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))
      );
      await viewer.locator('[role=grid]').focus();
      await page.keyboard.press('ControlOrMeta+End');
      const message = `${width} × ${height}, zoom ${zoom}`;
      await expect.poll(() => viewer.evaluate(findSelected), { message }).toBe('whole');
      expect(await viewer.evaluate(findProblems), message).toEqual([]);
      if (zoom === 0 || width === 1000) await shoot(`size ${message}`);
    }
    await page.keyboard.press('ControlOrMeta+=');
    await page.keyboard.press('ControlOrMeta+=');
  }
});

test('nothing was asked for outside of VS Code', () => {
  const schemes = new Set(requests.map((url) => new URL(url).protocol));
  expect(requests.length).toBeGreaterThan(0);
  expect([...schemes].filter((scheme) => !/^(vscode-|blob:|data:|devtools:)/.test(scheme))).toEqual(
    []
  );
});
