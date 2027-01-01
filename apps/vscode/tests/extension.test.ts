import { expect, test, vi } from 'vitest';
import type { ExtensionContext, WebviewPanel } from 'vscode';
import { activate } from '../src/extension';
import type { Message, Request } from '../src/messages';
import { given, Uri } from './vscode';

vi.mock('vscode', () => import('./vscode'));

const SIZE = 20 * 2 ** 20;

/** A tab where messages arrive when the test says so. */
async function openTab() {
  activate({ extensionUri: Uri.file('/'), subscriptions: [] as unknown } as ExtensionContext);
  const sent: Message[] = [];
  const arrivals: (() => void)[] = [];
  const listen = vi.fn<(listener: (request: Request) => void) => void>();
  const onClose = vi.fn<(listener: () => void) => void>();
  const postMessage = (message: Message) => {
    sent.push(message);
    return new Promise<void>((resolve) => arrivals.push(resolve));
  };
  const panel = { webview: { postMessage, onDidReceiveMessage: listen }, onDidDispose: onClose };
  const document = { uri: Uri.file('/a.rds') } as never;
  await given.provider?.resolveCustomEditor(
    document,
    panel as unknown as WebviewPanel,
    {} as never
  );
  return {
    ask: (request: Request) => listen.mock.lastCall?.[0](request),
    close: () => onClose.mock.lastCall?.[0](),
    /** Lets all that was sent arrive, and gives the first byte of each part that leaves then. */
    async next(): Promise<unknown[]> {
      sent.length = 0;
      for (const arrive of arrivals.splice(0)) arrive();
      await new Promise((resolve) => setTimeout(resolve, 20));
      return sent.map((message) => message.type === 'part' && message.bytes[0]);
    },
  };
}

test('a few parts leave ahead, and a new request stops them', async () => {
  const tab = await openTab();
  given.content = new Uint8Array(SIZE).fill(1);
  tab.ask('read');
  expect(await tab.next()).toEqual(Array(8).fill(1));
  // The file changes: what was read before stays whole.
  given.content = new Uint8Array(SIZE).fill(2);
  expect(await tab.next()).toEqual(Array(8).fill(1));
  tab.ask('read');
  expect(await tab.next()).toEqual(Array(8).fill(2));
});

test('nothing more is sent to a closed tab', async () => {
  const tab = await openTab();
  given.content = new Uint8Array(SIZE);
  tab.ask('read');
  expect(await tab.next()).toHaveLength(8);
  tab.ask('openWith');
  expect(await tab.next()).toHaveLength(8);
  tab.close();
  expect(await tab.next()).toEqual([]);
});
