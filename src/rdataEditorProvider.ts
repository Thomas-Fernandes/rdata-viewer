import * as vscode from 'vscode';
import { RDataDocument } from './rdataDocument';
import { PREPARE_OBJECT_R } from './prepareObject';

// Pinned: an upstream release must not change what users see.
const WEBR_URL = 'https://webr.r-wasm.org/v0.6.1/webr.mjs';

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
  <meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'nonce-${nonce}' https://webr.r-wasm.org https://cdn.jsdelivr.net 'unsafe-eval'; style-src 'unsafe-inline'; img-src data:; connect-src https://webr.r-wasm.org https://repo.r-wasm.org https://cdn.jsdelivr.net blob:; worker-src blob: https://cdn.jsdelivr.net;">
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

    /* Never leave a previous object's data on screen next to an error. */
    .error-message.visible ~ perspective-viewer {
      visibility: hidden;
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

    const PREPARE_OBJECT_R = ${toScriptLiteral(PREPARE_OBJECT_R)};
    const MAX_ROWS = 100000;

    function count(n, noun) {
      return n.toLocaleString() + ' ' + noun + (n === 1 ? '' : 's');
    }

    function setStatus(text, isError = false) {
      statusEl.textContent = text;
      statusEl.classList.toggle('error', isError);
    }

    function setLoading(show, text = '') {
      loadingOverlay.classList.toggle('hidden', !show);
      objectSelect.disabled = show;
      if (show) errorMessage.classList.remove('visible');
      if (text) loadingText.textContent = text;
    }

    function showError(message) {
      errorMessage.classList.add('visible');
      errorText.textContent = message.replace(/^Error in unknown source: /, '');
      setStatus('Error', true);
      setLoading(false);
    }

    // Initialize webR
    async function initWebR() {
      setLoading(true, 'Initializing webR...');

      try {
        const { WebR } = await import('${WEBR_URL}');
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

    // Read the file into the R environment "env" and show its first object
    async function loadFile(data, fileType) {
      setLoading(true, 'Reading file...');

      try {
        await webR.FS.writeFile('/tmp/data', data);
        await webR.evalRVoid(fileType === 'rds'
          ? 'env <- new.env(); env$object <- readRDS("/tmp/data")'
          : 'env <- new.env(); load("/tmp/data", envir = env)');
        await webR.FS.unlink('/tmp/data');

        const names = await (await webR.evalR('ls(env)')).toArray();
        if (names.length === 0) {
          throw new Error('No objects found in this file');
        }

        objectSelect.replaceChildren(...names.map((name) => new Option(name, name)));
        objectSelector.classList.toggle('visible', names.length > 1);

        await showObject(names[0]);
      } catch (err) {
        console.error('Load file error:', err);
        showError(err.message);
      }
    }

    // Show one object of the R environment in the grid
    async function showObject(name) {
      setLoading(true, 'Loading data...');

      try {
        await webR.objs.globalEnv.bind('object_name', name);
        await webR.objs.globalEnv.bind('max_rows', MAX_ROWS);
        await webR.evalRVoid('prepared <- (' + PREPARE_OBJECT_R + ')(env[[object_name]], max_rows)');

        const names = await (await webR.evalR('prepared$names')).toArray();
        const types = await (await webR.evalR('prepared$types')).toArray();
        const totalRows = await webR.evalRNumber('prepared$total_rows');
        const shownRows = await webR.evalRNumber('prepared$shown_rows');

        const schema = {};
        const columns = {};
        for (const [i, column] of names.entries()) {
          schema[column] = types[i];
          columns[column] = await (await webR.evalR('prepared$columns[[' + (i + 1) + ']]')).toArray();
        }
        await webR.evalRVoid('rm(prepared)');

        await displayData(schema, columns, shownRows);

        const rows = shownRows < totalRows
          ? 'first ' + shownRows.toLocaleString() + ' of ' + count(totalRows, 'row')
          : count(totalRows, 'row');
        setStatus(rows + ', ' + count(names.length, 'column'));
        setLoading(false);
      } catch (err) {
        console.error('Show object error:', err);
        showError(err.message);
      }
    }

    // Load columns into the Perspective viewer. The schema is explicit so that
    // Perspective never guesses a type from the values.
    async function displayData(schema, columns, rowCount) {
      const previousTable = currentTable;

      currentTable = await perspectiveWorker.table(schema);
      if (rowCount > 0) await currentTable.update(columns);
      await viewer.load(currentTable);

      // Perspective shows 2 decimals by default, which turns 0.0004 into 0.00.
      // Like R: 7 significant digits, but never round the integer part.
      const columnsConfig = {};
      for (const [column, type] of Object.entries(schema)) {
        if (type === 'float') {
          columnsConfig[column] = {
            number_format: {
              maximumFractionDigits: 0,
              maximumSignificantDigits: 7,
              roundingPriority: 'morePrecision',
            },
          };
        }
      }
      await viewer.restore({ columns_config: columnsConfig });

      if (previousTable) {
        await previousTable.delete();
      }
    }

    // Handle object selection change
    objectSelect.addEventListener('change', () => {
      showObject(objectSelect.value);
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

        await loadFile(bytes, message.fileType);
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

/** Serializes a string as a JS literal that is safe inside a <script> tag. */
function toScriptLiteral(value: string): string {
  return JSON.stringify(value).replace(/</g, '\\u003c');
}

function getNonce(): string {
  let text = '';
  const possible = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789';
  for (let i = 0; i < 32; i++) {
    text += possible.charAt(Math.floor(Math.random() * possible.length));
  }
  return text;
}
