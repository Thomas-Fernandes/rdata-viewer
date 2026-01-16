import * as vscode from 'vscode';
import { RDataEditorProvider } from './rdataEditorProvider';

export function activate(context: vscode.ExtensionContext): void {
  const disposables = RDataEditorProvider.register(context);
  context.subscriptions.push(...disposables);

  // Register command to open file with RData Viewer
  const openCommand = vscode.commands.registerCommand(
    'rdataViewer.openWithViewer',
    async (uri?: vscode.Uri) => {
      // Get URI from argument, active editor, or explorer selection
      const targetUri = uri ?? vscode.window.activeTextEditor?.document.uri;

      if (!targetUri) {
        vscode.window.showErrorMessage('No file selected');
        return;
      }

      const ext = targetUri.fsPath.toLowerCase();
      const viewType = ext.endsWith('.rds')
        ? 'rdataViewer.rdsEditor'
        : 'rdataViewer.rdataEditor';

      await vscode.commands.executeCommand('vscode.openWith', targetUri, viewType);
    }
  );

  context.subscriptions.push(openCommand);
}

export function deactivate(): void {
  // Nothing to clean up
}
