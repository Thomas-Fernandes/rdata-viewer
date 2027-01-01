import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { runVSCodeCommand } from '@vscode/test-electron';
import { type Disposable, open } from '@vscode/test-web';
import { type Browser, chromium, type Page } from 'playwright-core';
import { afterAll, beforeAll, expect, test } from 'vitest';
import { fixture, valid } from '../../../packages/engine/tests/files';
import { cell, status } from '../../../packages/ui/tests/look';
import { build } from '../../../tests/e2e/vscode';
import { openFile } from './viewer';

const PORT = 3217;

let dir: string;
let server: Disposable;
let browser: Browser;
let page: Page;
beforeAll(async () => {
  dir = await mkdtemp(join(tmpdir(), 'rdv-'));
  await writeFile(join(dir, 'people.rds'), valid('data-frame.rds'));
  await writeFile(join(dir, 'not-r.rds'), fixture('hostile/not-r.rds'));
  // The same build as on the desktop.
  const { stdout } = await runVSCodeCommand(['--version'], build);
  server = await open({
    browserType: 'none',
    quality: 'stable',
    commit: stdout.split('\n')[1],
    extensionDevelopmentPath: `${import.meta.dirname}/..`,
    folderPath: dir,
    port: PORT,
    testRunnerDataDir: join(build.cachePath, 'web'),
  });
  browser = await chromium.launch();
  page = await browser.newPage();
  await page.route(
    ({ hostname }) => !hostname.endsWith('localhost'),
    (route) => route.abort()
  );
  await page.goto(`http://localhost:${PORT}`);
});
afterAll(async () => {
  await browser?.close();
  server?.dispose();
  await rm(dir, { recursive: true, force: true });
});

test('a table opens in the web version', async () => {
  await page.getByRole('treeitem', { name: 'people.rds', exact: true }).waitFor();
  const viewer = await openFile(page, 'people.rds');
  await cell(viewer, 'Ana').click();
  await expect.poll(() => status(viewer)).toContain('name[1] Ana');
});

test('a file that is not an R file', async () => {
  const viewer = await openFile(page, 'not-r.rds');
  expect(await viewer.getByRole('heading').innerText()).toBe('This is not an R file');
});
