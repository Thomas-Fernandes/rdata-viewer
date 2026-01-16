import * as vscode from 'vscode';

export class RDataDocument implements vscode.CustomDocument {
  private readonly _uri: vscode.Uri;
  private readonly _data: Uint8Array;

  private constructor(uri: vscode.Uri, data: Uint8Array) {
    this._uri = uri;
    this._data = data;
  }

  static async create(uri: vscode.Uri): Promise<RDataDocument> {
    const data = await vscode.workspace.fs.readFile(uri);
    return new RDataDocument(uri, data);
  }

  get uri(): vscode.Uri {
    return this._uri;
  }

  get data(): Uint8Array {
    return this._data;
  }

  get dataBase64(): string {
    let binary = '';
    const bytes = this._data;
    const len = bytes.byteLength;
    for (let i = 0; i < len; i++) {
      binary += String.fromCharCode(bytes[i]);
    }
    return btoa(binary);
  }

  dispose(): void {
    // No resources to dispose
  }
}
