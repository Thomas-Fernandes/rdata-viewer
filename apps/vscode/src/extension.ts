import * as vscode from 'vscode';
import type { Message, Request } from './messages';
import { sendParts } from './parts';
import { nameOf, watch } from './watch';

export function activate({ extensionUri, subscriptions }: vscode.ExtensionContext): void {
  /** Not a Buffer, which VS Code gives: a page does not receive it as bytes. */
  const built = async (name: string) =>
    new Uint8Array(
      await vscode.workspace.fs.readFile(vscode.Uri.joinPath(extensionUri, 'dist', name))
    );

  const provider: vscode.CustomReadonlyEditorProvider = {
    openCustomDocument: (uri) => ({ uri, dispose() {} }),
    async resolveCustomEditor({ uri }, panel) {
      const { webview } = panel;
      const send = (message: Message) => webview.postMessage(message);
      let reading = new AbortController();
      webview.onDidReceiveMessage(async (request: Request) => {
        if (request === 'openWith') {
          return vscode.commands.executeCommand('workbench.action.reopenWithEditor');
        }
        reading.abort();
        reading = new AbortController();
        const { signal } = reading;
        if (request === 'start') {
          // The page says what it cannot start.
          const wasm = await built('engine.wasm').catch(() => new Uint8Array());
          send({ type: 'engine', wasm });
        }
        return sendFile(uri, send, signal);
      });
      const watcher = watch(uri, () => send({ type: 'changed' }));
      panel.onDidDispose(() => {
        reading.abort();
        watcher.dispose();
      });
      webview.options = { enableScripts: true, localResourceRoots: [] };
      webview.html = new TextDecoder().decode(await built('page.html'));
    },
  };
  subscriptions.push(
    vscode.window.registerCustomEditorProvider('rdataViewerNext.file', provider, {
      webviewOptions: { retainContextWhenHidden: true },
      supportsMultipleEditorsPerDocument: true,
    })
  );
}

async function sendFile(
  uri: vscode.Uri,
  send: (message: Message) => Thenable<unknown>,
  signal: AbortSignal
): Promise<void> {
  const name = nameOf(uri);
  try {
    const bytes = await vscode.workspace.fs.readFile(uri);
    await sendParts({ name, size: bytes.length }, bytes, send, signal);
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    send({ type: 'failure', file: { name, size: 0 }, message });
  }
}
