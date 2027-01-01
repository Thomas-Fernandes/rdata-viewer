import type { CustomReadonlyEditorProvider } from 'vscode';

// What the extension uses of VS Code, for the tests without it.

/** What the tests give, and what they receive. */
export const given: { content: Uint8Array; provider?: CustomReadonlyEditorProvider } = {
  content: new Uint8Array(),
};

const file = (path: string) => ({ path, fsPath: path, scheme: 'file' });
type Listener = (uri: ReturnType<typeof file>) => void;
export const listeners: Listener[] = [];
export function change(path: string): void {
  for (const listener of listeners) listener(file(path));
}

export const Uri = {
  file,
  joinPath: ({ path }: { path: string }, ...names: string[]) => file([path, ...names].join('/')),
};
export class RelativePattern {}
export class Disposable {
  constructor(readonly dispose: () => void) {}
}
export const commands = { executeCommand() {} };
export const workspace = {
  fs: { readFile: async () => given.content },
  createFileSystemWatcher: () => ({
    onDidChange: (listener: Listener) => void listeners.push(listener),
    onDidCreate() {},
    dispose() {},
  }),
};
export const window = {
  registerCustomEditorProvider(_: string, provider: CustomReadonlyEditorProvider) {
    given.provider = provider;
  },
};
