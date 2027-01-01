import { mkdtemp, rename, rm, symlink, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { expect, test, vi } from 'vitest';
import { watch } from '../src/watch';
import { change, listeners, Uri } from './vscode';

vi.mock('vscode', () => import('./vscode'));

test('the new target of a link is read again once it is watched', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'rdv-'));
  const link = join(dir, 'link.rds');
  for (const name of ['old', 'new']) await writeFile(join(dir, name), '');
  await symlink(join(dir, 'old'), link, 'file');
  const onChange = vi.fn();
  const watcher = watch(Uri.file(link) as never, onChange);
  // That of the link, and that of its target.
  await expect.poll(() => listeners.length).toBe(2);

  // It can change before VS Code watches it, which says nothing then.
  await symlink(join(dir, 'new'), join(dir, 'next'), 'file');
  await rename(join(dir, 'next'), link);
  change(link);
  await expect.poll(() => onChange.mock.calls.length).toBe(2);

  // The same target is read once, and so is a file that is written in several times.
  change(link);
  await new Promise((resolve) => setTimeout(resolve, 100));
  change(link);
  await new Promise((resolve) => setTimeout(resolve, 1_000));
  expect(onChange).toHaveBeenCalledTimes(3);
  watcher.dispose();
  await rm(dir, { recursive: true });
});
