import * as vscode from 'vscode';

/** A program often writes a file in several times. */
const REST = 300;

/** Tells when a file has changed, once it is at rest. */
export function watch(uri: vscode.Uri, onChange: () => void): vscode.Disposable {
  let rest: ReturnType<typeof setTimeout> | undefined;
  const see = () => {
    clearTimeout(rest);
    rest = setTimeout(async () => {
      onChange();
      // What changed before VS Code watched the new target of a link was not seen.
      if (await follow()) see();
    }, REST);
  };
  const own = watchName(uri, see);
  let target = { path: uri.path, watcher: own };
  let isOver = false;

  /** Says whether a link has another target. */
  async function follow(): Promise<boolean> {
    const real = await targetOf(uri);
    if (isOver || !real || real.path === target.path) return false;
    if (target.watcher !== own) target.watcher.dispose();
    target = { path: real.path, watcher: watchName(real, see) };
    return true;
  }
  follow();

  return new vscode.Disposable(() => {
    isOver = true;
    clearTimeout(rest);
    own.dispose();
    target.watcher.dispose();
  });
}

function watchName(uri: vscode.Uri, onChange: () => void): vscode.Disposable {
  // Its name could be read as a pattern.
  const folder = new vscode.RelativePattern(vscode.Uri.joinPath(uri, '..'), '*');
  const watcher = vscode.workspace.createFileSystemWatcher(folder, false, false, true);
  const see = (changed: vscode.Uri) => {
    if (keyOf(changed) === keyOf(uri)) onChange();
  };
  watcher.onDidChange(see);
  // Many programs write another file, and give it this name.
  watcher.onDidCreate(see);
  return watcher;
}

/**
 * Some systems ignore the case of names, or write their accents in another way.
 * On the others, a file may be read again for nothing.
 */
const keyOf = (uri: vscode.Uri) => nameOf(uri).normalize().toLowerCase();

export const nameOf = ({ path }: vscode.Uri) => path.slice(path.lastIndexOf('/') + 1);

/** What a link points to. Nothing in the web version, or when the file is not there. */
async function targetOf(uri: vscode.Uri): Promise<vscode.Uri | undefined> {
  if (uri.scheme !== 'file') return undefined;
  try {
    const { realpath } = await import('node:fs/promises');
    return vscode.Uri.file(await realpath(uri.fsPath));
  } catch {
    return undefined;
  }
}
