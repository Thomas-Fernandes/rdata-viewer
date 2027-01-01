import * as vscode from 'vscode';
import { forPage } from './bytes';
import type { Message, Request } from './messages';
import { nameOf, watch } from './watch';

export function activate({ extensionUri, subscriptions }: vscode.ExtensionContext): void {
  const built = (name: string) => bytesAt(vscode.Uri.joinPath(extensionUri, 'dist', name));

  const provider: vscode.CustomReadonlyEditorProvider = {
    openCustomDocument: (uri) => ({ uri, dispose() {} }),
    async resolveCustomEditor({ uri }, panel) {
      const { webview } = panel;
      const send = (message: Message) => webview.postMessage(message);
      webview.onDidReceiveMessage(async (request: Request) => {
        if (request === 'openWith') {
          return vscode.commands.executeCommand('workbench.action.reopenWithEditor');
        }
        if (request === 'start') {
          // The page says what it cannot start.
          const wasm = await built('engine.wasm').catch(() => new Uint8Array());
          send({ type: 'engine', wasm });
        }
        return send(await readFile(uri));
      });
      const watcher = watch(uri, () => send({ type: 'changed' }));
      panel.onDidDispose(() => watcher.dispose());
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

const bytesAt = async (uri: vscode.Uri) => forPage(await vscode.workspace.fs.readFile(uri));

async function readFile(uri: vscode.Uri): Promise<Message> {
  const name = nameOf(uri);
  try {
    const bytes = await bytesAt(uri);
    return { type: 'file', file: { name, size: bytes.length }, bytes };
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    return { type: 'failure', file: { name, size: 0 }, message };
  }
}
