import * as vscode from 'vscode';
import { RDataDocument } from './rdataDocument';

export type FileType = 'rds' | 'rdata';

export class RDataEditorProvider implements vscode.CustomReadonlyEditorProvider<RDataDocument> {
  private static readonly viewTypeRds = 'rdataViewer.rdsEditor';
  private static readonly viewTypeRData = 'rdataViewer.rdataEditor';

  constructor(
    private readonly context: vscode.ExtensionContext,
    private readonly fileType: FileType
  ) {}

  static register(context: vscode.ExtensionContext): vscode.Disposable[] {
    const rdsProvider = new RDataEditorProvider(context, 'rds');
    const rdataProvider = new RDataEditorProvider(context, 'rdata');

    return [
      vscode.window.registerCustomEditorProvider(
        RDataEditorProvider.viewTypeRds,
        rdsProvider,
        {
          webviewOptions: { retainContextWhenHidden: true },
          supportsMultipleEditorsPerDocument: false,
        }
      ),
      vscode.window.registerCustomEditorProvider(
        RDataEditorProvider.viewTypeRData,
        rdataProvider,
        {
          webviewOptions: { retainContextWhenHidden: true },
          supportsMultipleEditorsPerDocument: false,
        }
      ),
    ];
  }

  async openCustomDocument(
    uri: vscode.Uri,
    _openContext: vscode.CustomDocumentOpenContext,
    _token: vscode.CancellationToken
  ): Promise<RDataDocument> {
    return RDataDocument.create(uri);
  }

  async resolveCustomEditor(
    document: RDataDocument,
    webviewPanel: vscode.WebviewPanel,
    _token: vscode.CancellationToken
  ): Promise<void> {
    webviewPanel.webview.options = {
      enableScripts: true,
    };

    webviewPanel.webview.html = this.getHtmlForWebview(webviewPanel.webview);

    // Send file data to webview once it's ready
    webviewPanel.webview.onDidReceiveMessage(
      (message) => {
        if (message.type === 'ready') {
          webviewPanel.webview.postMessage({
            type: 'loadFile',
            fileName: document.uri.fsPath.split(/[/\\]/).pop() || 'unknown',
            fileType: this.fileType,
            data: document.dataBase64,
          });
        }
      },
      undefined,
      this.context.subscriptions
    );
  }

  private getHtmlForWebview(webview: vscode.Webview): string {
    const nonce = getNonce();

    return `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'nonce-${nonce}' https://webr.r-wasm.org https://cdn.jsdelivr.net 'unsafe-eval'; style-src 'unsafe-inline'; connect-src https://webr.r-wasm.org https://repo.r-wasm.org https://cdn.jsdelivr.net blob:; worker-src blob: https://cdn.jsdelivr.net;">
  <title>RData Viewer</title>
  <style>
    :root {
      --glass-bg: rgba(255, 255, 255, 0.05);
      --glass-border: rgba(255, 255, 255, 0.1);
      --glass-shadow: rgba(0, 0, 0, 0.1);
      --text-primary: var(--vscode-foreground);
      --text-secondary: var(--vscode-descriptionForeground);
      --accent: var(--vscode-focusBorder);
      --error: var(--vscode-errorForeground);
      --bg: var(--vscode-editor-background);
    }

    * {
      box-sizing: border-box;
      margin: 0;
      padding: 0;
    }

    body {
      font-family: var(--vscode-font-family);
      font-size: var(--vscode-font-size);
      color: var(--text-primary);
      background: var(--bg);
      height: 100vh;
      overflow: hidden;
    }

    .container {
      display: flex;
      flex-direction: column;
      height: 100vh;
      padding: 16px;
      gap: 12px;
    }

    .toolbar {
      display: flex;
      align-items: center;
      gap: 12px;
      padding: 12px 16px;
      background: var(--glass-bg);
      backdrop-filter: blur(12px);
      -webkit-backdrop-filter: blur(12px);
      border: 1px solid var(--glass-border);
      border-radius: 12px;
      box-shadow: 0 4px 16px var(--glass-shadow);
    }

    .toolbar-title {
      font-weight: 600;
      font-size: 14px;
      flex: 1;
    }

    .object-selector {
      display: none;
      align-items: center;
      gap: 8px;
    }

    .object-selector.visible {
      display: flex;
    }

    .object-selector label {
      font-size: 12px;
      color: var(--text-secondary);
    }

    .object-selector select {
      background: var(--glass-bg);
      border: 1px solid var(--glass-border);
      border-radius: 6px;
      padding: 4px 8px;
      color: var(--text-primary);
      font-size: 12px;
      cursor: pointer;
    }

    .object-selector select:focus {
      outline: none;
      border-color: var(--accent);
    }

    .status {
      font-size: 12px;
      color: var(--text-secondary);
      padding: 4px 8px;
      background: var(--glass-bg);
      border-radius: 6px;
    }

    .status.error {
      color: var(--error);
      background: rgba(255, 0, 0, 0.1);
    }

    .viewer-container {
      flex: 1;
      position: relative;
      background: var(--glass-bg);
      backdrop-filter: blur(12px);
      -webkit-backdrop-filter: blur(12px);
      border: 1px solid var(--glass-border);
      border-radius: 12px;
      box-shadow: 0 4px 16px var(--glass-shadow);
      overflow: hidden;
    }

    perspective-viewer {
      position: absolute;
      top: 0;
      left: 0;
      right: 0;
      bottom: 0;
    }

    .loading-overlay {
      position: absolute;
      top: 0;
      left: 0;
      right: 0;
      bottom: 0;
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      gap: 16px;
      background: var(--glass-bg);
      backdrop-filter: blur(12px);
      -webkit-backdrop-filter: blur(12px);
      z-index: 100;
    }

    .loading-overlay.hidden {
      display: none;
    }

    .spinner {
      width: 40px;
      height: 40px;
      border: 3px solid var(--glass-border);
      border-top-color: var(--accent);
      border-radius: 50%;
      animation: spin 1s linear infinite;
    }

    @keyframes spin {
      to { transform: rotate(360deg); }
    }

    .loading-text {
      font-size: 14px;
      color: var(--text-secondary);
    }

    .error-message {
      display: none;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      gap: 12px;
      padding: 24px;
      text-align: center;
    }

    .error-message.visible {
      display: flex;
    }

    .error-message h3 {
      color: var(--error);
      font-size: 16px;
    }

    .error-message p {
      color: var(--text-secondary);
      font-size: 13px;
      max-width: 400px;
    }
  </style>
</head>
<body>
  <div class="container">
    <div class="toolbar">
      <span class="toolbar-title" id="fileName">Loading...</span>
      <div class="object-selector" id="objectSelector">
        <label for="objectSelect">Object:</label>
        <select id="objectSelect"></select>
      </div>
      <span class="status" id="status">Initializing...</span>
    </div>
    <div class="viewer-container">
      <div class="loading-overlay" id="loadingOverlay">
        <div class="spinner"></div>
        <span class="loading-text" id="loadingText">Initializing webR...</span>
      </div>
      <div class="error-message" id="errorMessage">
        <h3>Error Loading File</h3>
        <p id="errorText"></p>
      </div>
      <perspective-viewer id="viewer"></perspective-viewer>
    </div>
  </div>
  <script nonce="${nonce}" type="module">
    // Message handling
    const vscode = acquireVsCodeApi();

    // DOM elements
    const fileNameEl = document.getElementById('fileName');
    const statusEl = document.getElementById('status');
    const loadingOverlay = document.getElementById('loadingOverlay');
    const loadingText = document.getElementById('loadingText');
    const errorMessage = document.getElementById('errorMessage');
    const errorText = document.getElementById('errorText');
    const objectSelector = document.getElementById('objectSelector');
    const objectSelect = document.getElementById('objectSelect');
    const viewer = document.getElementById('viewer');

    // State
    let webR = null;
    let perspectiveWorker = null;
    let currentTable = null;
    let rdataObjects = {};

    function setStatus(text, isError = false) {
      statusEl.textContent = text;
      statusEl.classList.toggle('error', isError);
    }

    function setLoading(show, text = '') {
      loadingOverlay.classList.toggle('hidden', !show);
      if (text) loadingText.textContent = text;
    }

    function showError(message) {
      errorMessage.classList.add('visible');
      errorText.textContent = message;
      setLoading(false);
    }

    // Initialize webR
    async function initWebR() {
      setLoading(true, 'Initializing webR...');

      try {
        const { WebR } = await import('https://webr.r-wasm.org/latest/webr.mjs');
        webR = new WebR();
        await webR.init();
        setStatus('webR ready');
        return true;
      } catch (err) {
        console.error('webR init error:', err);
        showError('Failed to initialize webR: ' + err.message);
        return false;
      }
    }

    // Initialize Perspective
    async function initPerspective() {
      setLoading(true, 'Initializing Perspective...');

      try {
        const perspective = await import('https://cdn.jsdelivr.net/npm/@finos/perspective@3.1.3/dist/cdn/perspective.js');
        await import('https://cdn.jsdelivr.net/npm/@finos/perspective-viewer@3.1.3/dist/cdn/perspective-viewer.js');
        await import('https://cdn.jsdelivr.net/npm/@finos/perspective-viewer-datagrid@3.1.3/dist/cdn/perspective-viewer-datagrid.js');

        perspectiveWorker = await perspective.default.worker();
        setStatus('Ready');
        return true;
      } catch (err) {
        console.error('Perspective init error:', err);
        showError('Failed to initialize Perspective: ' + err.message);
        return false;
      }
    }

    // Load RDS file
    async function loadRdsFile(data) {
      setLoading(true, 'Reading RDS file...');

      try {
        // Write file to webR filesystem
        await webR.FS.writeFile('/tmp/data.rds', data);

        // Read the RDS file
        await webR.evalRVoid('data <- readRDS("/tmp/data.rds")');

        // Check if it's a data.frame
        const isDataFrame = await webR.evalRBoolean('is.data.frame(data)');

        if (!isDataFrame) {
          // Try to convert to data.frame
          const canConvert = await webR.evalRBoolean('is.matrix(data) || is.list(data)');
          if (canConvert) {
            await webR.evalRVoid('data <- as.data.frame(data)');
          } else {
            throw new Error('Object is not a data.frame and cannot be converted');
          }
        }

        // Get row count
        const nrow = await webR.evalRNumber('nrow(data)');
        const ncol = await webR.evalRNumber('ncol(data)');

        // Limit rows for large files
        const maxRows = 100000;
        if (nrow > maxRows) {
          await webR.evalRVoid(\`data <- head(data, \${maxRows})\`);
          setStatus(\`Showing \${maxRows.toLocaleString()} of \${nrow.toLocaleString()} rows\`);
        } else {
          setStatus(\`\${nrow.toLocaleString()} rows, \${ncol} columns\`);
        }

        // Convert to JSON
        const result = await webR.evalR('data');
        const jsonData = await result.toD3();

        await displayData(jsonData);
      } catch (err) {
        console.error('Load RDS error:', err);
        showError('Failed to load RDS file: ' + err.message);
      }
    }

    // Load RData file
    async function loadRDataFile(data) {
      setLoading(true, 'Reading RData file...');

      try {
        // Write file to webR filesystem
        await webR.FS.writeFile('/tmp/data.RData', data);

        // Create a new environment and load data into it
        await webR.evalRVoid('env <- new.env(); load("/tmp/data.RData", envir=env)');

        // Get list of objects
        const objectsResult = await webR.evalR('ls(envir=env)');
        const objects = await objectsResult.toArray();

        if (objects.length === 0) {
          throw new Error('No objects found in RData file');
        }

        // Store object names
        rdataObjects = {};
        for (const name of objects) {
          rdataObjects[name] = true;
        }

        // Populate object selector
        objectSelect.innerHTML = '';
        for (const name of objects) {
          const option = document.createElement('option');
          option.value = name;
          option.textContent = name;
          objectSelect.appendChild(option);
        }

        if (objects.length > 1) {
          objectSelector.classList.add('visible');
        }

        // Load first object
        await loadRDataObject(objects[0]);
      } catch (err) {
        console.error('Load RData error:', err);
        showError('Failed to load RData file: ' + err.message);
      }
    }

    // Load specific object from RData
    async function loadRDataObject(objectName) {
      setLoading(true, \`Loading \${objectName}...\`);

      try {
        // Check if it's a data.frame
        const isDataFrame = await webR.evalRBoolean(\`is.data.frame(env[[\${JSON.stringify(objectName)}]])\`);

        if (!isDataFrame) {
          // Try to convert
          const canConvert = await webR.evalRBoolean(\`is.matrix(env[[\${JSON.stringify(objectName)}]]) || is.list(env[[\${JSON.stringify(objectName)}]])\`);
          if (canConvert) {
            await webR.evalRVoid(\`env[[\${JSON.stringify(objectName)}]] <- as.data.frame(env[[\${JSON.stringify(objectName)}]])\`);
          } else {
            showError(\`Object "\${objectName}" is not a data.frame and cannot be converted\`);
            return;
          }
        }

        // Get row count
        const nrow = await webR.evalRNumber(\`nrow(env[[\${JSON.stringify(objectName)}]])\`);
        const ncol = await webR.evalRNumber(\`ncol(env[[\${JSON.stringify(objectName)}]])\`);

        // Limit rows
        const maxRows = 100000;
        let dataExpr = \`env[[\${JSON.stringify(objectName)}]]\`;
        if (nrow > maxRows) {
          dataExpr = \`head(env[[\${JSON.stringify(objectName)}]], \${maxRows})\`;
          setStatus(\`\${objectName}: \${maxRows.toLocaleString()} of \${nrow.toLocaleString()} rows\`);
        } else {
          setStatus(\`\${objectName}: \${nrow.toLocaleString()} rows, \${ncol} columns\`);
        }

        // Convert to JSON
        const result = await webR.evalR(dataExpr);
        const jsonData = await result.toD3();

        await displayData(jsonData);
      } catch (err) {
        console.error('Load object error:', err);
        showError(\`Failed to load object "\${objectName}": \` + err.message);
      }
    }

    // Display data in Perspective viewer
    async function displayData(jsonData) {
      setLoading(true, 'Rendering data...');

      try {
        // Clean up previous table
        if (currentTable) {
          await currentTable.delete();
        }

        // Create new table
        currentTable = await perspectiveWorker.table(jsonData);

        // Load into viewer
        await viewer.load(currentTable);

        setLoading(false);
      } catch (err) {
        console.error('Display error:', err);
        showError('Failed to display data: ' + err.message);
      }
    }

    // Handle object selection change
    objectSelect.addEventListener('change', () => {
      loadRDataObject(objectSelect.value);
    });

    // Handle messages from extension
    window.addEventListener('message', async (event) => {
      const message = event.data;

      if (message.type === 'loadFile') {
        fileNameEl.textContent = message.fileName;

        // Decode base64 to Uint8Array
        const binary = atob(message.data);
        const bytes = new Uint8Array(binary.length);
        for (let i = 0; i < binary.length; i++) {
          bytes[i] = binary.charCodeAt(i);
        }

        if (message.fileType === 'rds') {
          await loadRdsFile(bytes);
        } else {
          await loadRDataFile(bytes);
        }
      }
    });

    // Initialize and notify extension we're ready
    async function init() {
      const webRReady = await initWebR();
      if (!webRReady) return;

      const perspectiveReady = await initPerspective();
      if (!perspectiveReady) return;

      vscode.postMessage({ type: 'ready' });
    }

    init();
  </script>
</body>
</html>`;
  }
}

function getNonce(): string {
  let text = '';
  const possible = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789';
  for (let i = 0; i < 32; i++) {
    text += possible.charAt(Math.floor(Math.random() * possible.length));
  }
  return text;
}
