import { type Explorer, type Failure, open, type Questions } from '@rdata-viewer/engine';
import { options } from 'preact';
import { type Version, Viewer } from '../src';

type Bytes = Uint8Array<ArrayBuffer>;

const calls: string[] = [];
let version: () => Version;
const viewer = new Viewer(document.body, {
  async read() {
    calls.push('read');
    return version();
  },
  openWith: () => calls.push('openWith'),
});
let shown: Explorer;
let accepted: Explorer;
const held: (() => void)[] = [];
/** Those that wait, when the engine is slow. */
let openings: (() => void)[] | undefined;

const page = {
  /** What the viewer asked for. */
  calls,
  /** How many times a line of the tree was drawn. */
  drawn: 0,
  /** How many times the rows of a view were asked for. */
  arranged: 0,
  async show(wasm: Bytes, name: string, file: Bytes, size = file.length) {
    const openFile = async () => {
      await new Promise<void>((resolve) => (openings ? openings.push(resolve) : resolve()));
      const answer = await open(await WebAssembly.compile(wasm), file.slice(), 'UTC');
      if (answer.ok) {
        shown = answer.value;
        const { arrange } = shown;
        shown.arrange = (...args) => {
          page.arranged++;
          return arrange(...args);
        };
      }
      return answer;
    };
    version = () => ({ file: { name, size }, opened: openFile() });
    await viewer.refresh();
  },
  /** From now on, a file opens when the test says so. */
  slow() {
    openings = [];
  },
  /** Opens those that wait, and says how many they were. */
  finish(): number {
    const waiting = openings?.splice(0) ?? [];
    for (const go of waiting) go();
    return waiting.length;
  },
  /** From now on, or only once, the engine fails to answer this question. */
  refuse(question: keyof Questions, kind: Failure['kind'], isOnce = false) {
    accepted = { ...shown };
    shown[question] = async () => {
      if (isOnce) page.accept();
      return { ok: false, failure: { kind, message: 'no room' } };
    };
  },
  /** From now on, the engine answers this question when the test says so. */
  hold(question: keyof Questions) {
    accepted = { ...shown };
    const ask = shown[question] as (...args: unknown[]) => Promise<never>;
    shown[question] = async (...args: unknown[]) => {
      await new Promise<void>((resolve) => held.push(resolve));
      return ask(...args);
    };
  },
  /** It answers again, and says how many questions were held. */
  accept(): number {
    Object.assign(shown, accepted);
    const waiting = held.splice(0);
    for (const go of waiting) go();
    return waiting.length;
  },
};
options.vnode = ({ type, props }) => {
  if (type === 'button' && 'role' in props && props.role === 'treeitem') page.drawn++;
};
export type FilePage = typeof page;
Object.assign(window, { page });
