import type {
  Answer,
  Code,
  Column,
  Element,
  Explorer,
  Failure,
  Questions,
  Table,
} from '@rdata-viewer/engine';
import type { Cell, Place } from './grid/Grid';
import { isCode, isDataFrame, placeOf } from './words';

/** What the right side shows. */
export type Screen = { element: Element } & (
  | { kind: 'table'; table: Table; place: Place }
  | { kind: 'code'; code: Code }
  | { kind: 'list' }
  | { kind: 'nothing' }
  | { kind: 'failure'; failure: Failure }
);

type Ask<Name extends keyof Questions> = (
  ...args: Parameters<Questions[Name]>
) => Promise<Answer<ReturnType<Questions[Name]>>>;

/** Elements that are asked for at once. */
const PAGE = 1000;

/** An open file: what is on the screen, and what the tree shows. Elements are kept by path. */
export class Session {
  roots: Element[] = [];
  /** The element that was asked for last: the screen may not show it yet. */
  current: Element | undefined;
  screen: Screen | undefined;
  /** The whole file cannot be used any more. */
  failure: Failure | undefined;
  private readonly open = new Map<string, Element>();
  private readonly inner = new Map<string, Element[]>();
  private readonly parents = new Map<string, Element>();
  private readonly places = new Map<Element, Place>();
  /** Why the elements under some others could not come. */
  private readonly refusals = new Map<string, Failure>();

  constructor(
    private readonly explorer: Explorer,
    private readonly fileName: string,
    private readonly redraw: () => void
  ) {}

  /** Shows the first object, or what the session before it was showing. */
  async start(before?: Session): Promise<void> {
    const objects = await this.ask('objects');
    if (!objects.ok) {
      this.failure = objects.failure;
      return;
    }
    this.roots = objects.value;
    const [first, second] = this.roots;
    if (!first) return;
    if (!second) await this.load(first);
    const same = before && (await this.restore(before));
    // The user may have closed it since the start.
    if (!same && !second) this.open.set(first.path, first);
    await this.display(same ?? first);
  }

  close(): void {
    this.explorer.close();
  }

  /** Once the engine has stopped, the whole file is lost. */
  async ask<Name extends keyof Questions>(
    name: Name,
    ...args: Parameters<Questions[Name]>
  ): Promise<Answer<ReturnType<Questions[Name]>>> {
    const questions: { [Name in keyof Questions]: Ask<Name> } = this.explorer;
    const ask: Ask<Name> = questions[name];
    const answer = await ask(...args);
    if (!answer.ok && answer.failure.kind === 'stopped') {
      this.failure = answer.failure;
      this.redraw();
    }
    return answer;
  }

  /** When there is only one table, or one piece of code, a tree says nothing. */
  get hasTree(): boolean {
    const [first] = this.roots;
    return this.roots.length > 1 || (first !== undefined && this.canOpen(first));
  }

  /** What the keys reach first in the tree: what is shown, or the closed element that holds it. */
  get entry(): Element | undefined {
    const trail = this.current ? this.trail(this.current) : [];
    return trail.find((element) => !this.isOpen(element)) ?? this.current;
  }

  /** The object of an .rds file has no name. */
  nameOf({ path, name }: Element): string {
    return path ? name.text : this.fileName.replace(/\.\w+$/, '');
  }

  /** What R calls one cell of a table. */
  nameOfCell(element: Element, column: Column, cell: Cell): string {
    if (isDataFrame(element)) return `${column.name.text}[${cell.row + 1}]`;
    const array = element.role === 'slice' ? this.parents.get(element.path) : undefined;
    if (!array) return placeOf(this.nameOf(element), element, cell);
    const slices = this.children(array).filter(({ role }) => role === 'slice');
    const slice = slices.findIndex(({ path }) => path === element.path);
    return placeOf(this.nameOf(array), array, cell, slice);
  }

  /** Shows it, in the tree too. */
  async show(element: Element): Promise<void> {
    for (const around of this.trail(element).slice(0, -1)) this.open.set(around.path, around);
    await this.display(element);
  }

  private async display(element: Element): Promise<void> {
    this.current = element;
    this.redraw();
    if (this.screen?.element === element) return;
    const screen = await this.look(element);
    // Something else was asked for since.
    if (this.current !== element) return;
    this.screen = screen;
    this.redraw();
  }

  async toggle(element: Element): Promise<void> {
    if (!this.open.delete(element.path)) {
      this.open.set(element.path, element);
      await this.load(element);
    }
    this.redraw();
  }

  isOpen(element: Element): boolean {
    return this.open.has(element.path) && this.canOpen(element);
  }

  canOpen(element: Element): boolean {
    if (isVector(element) || element.children === 0) return false;
    return !element.isTable || this.inside(element).length > 0 || this.refusals.has(element.path);
  }

  /** The known elements under this one. */
  children({ path }: Element): Element[] {
    return this.inner.get(path) ?? [];
  }

  /** Those that have a line in the tree: not the columns that the table shows. */
  inside(element: Element): Element[] {
    return this.children(element).filter((child) => hasLine(child, element));
  }

  /** Why its elements, or the next ones, could not come. */
  refusalOf({ path }: Element): Failure | undefined {
    return this.refusals.get(path);
  }

  /** Some of its elements are known, but not all. */
  hasMore(element: Element): boolean {
    const { length } = this.children(element);
    return length > 0 && length < element.children;
  }

  /** This element, after those that hold it. */
  trail(element: Element): Element[] {
    const parent = this.parents.get(element.path);
    return parent ? [...this.trail(parent), element] : [element];
  }

  async loadMore(element: Element): Promise<Failure | undefined> {
    const before = this.children(element);
    const { length } = before;
    const answer = await this.ask('children', element.path, length, length + PAGE);
    if (!answer.ok) {
      this.refusals.set(element.path, answer.failure);
      this.redraw();
      return answer.failure;
    }
    this.refusals.delete(element.path);
    for (const child of answer.value) this.parents.set(child.path, element);
    this.inner.set(element.path, [...before, ...answer.value]);
    this.redraw();
    return undefined;
  }

  /** Loads the first elements at least, and as many as `count`. */
  private async load(element: Element, count = 1): Promise<Failure | undefined> {
    if (this.children(element).length >= Math.min(count, element.children)) return undefined;
    return (await this.loadMore(element)) ?? this.load(element, count);
  }

  private async look(element: Element): Promise<Screen> {
    if (element.isTable) {
      const table = await this.ask('table', element.path);
      if (!table.ok) return { kind: 'failure', element, failure: table.failure };
      const place = placeIn(table.value, this.places.get(element));
      this.places.set(element, place);
      // It can hold other tables, which the tree shows.
      if (!isVector(element)) this.load(element, element.children);
      return { kind: 'table', element, table: table.value, place };
    }
    if (isCode(element)) {
      const code = await this.ask('code', element.path);
      if (!code.ok) return { kind: 'failure', element, failure: code.failure };
      return { kind: 'code', element, code: code.value };
    }
    const failure = await this.load(element);
    if (failure) return { kind: 'failure', element, failure };
    return { kind: this.children(element).length > 0 ? 'list' : 'nothing', element };
  }

  /** Opens what was open, and gives what was shown. */
  private async restore(before: Session): Promise<Element | undefined> {
    for (const element of before.open.values()) {
      const same = await this.findAgain(before, element);
      if (same) this.open.set(same.path, same);
    }
    for (const [element, place] of before.places) {
      const same = await this.findAgain(before, element);
      if (same) this.places.set(same, await this.follow(before, element, same, place));
    }
    return before.current && this.findAgain(before, before.current);
  }

  /** The same place, where the columns may have moved. */
  private async follow(before: Session, from: Element, to: Element, place: Place): Promise<Place> {
    const find = async (column: number) => {
      const old = await before.ask('columns', from.path, column, column + 1);
      const name = old.ok ? old.value[0]?.name.text : undefined;
      return name === undefined ? undefined : this.findColumn(to, name, column);
    };
    const { x, cell } = place;
    const widths = new Map<number, number>();
    for (const [column, width] of place.widths) {
      const now = await find(column);
      if (now !== undefined) widths.set(now, width);
    }
    // At the start, the user also wants to see what comes before.
    const first = x > 0 ? await find(Math.floor(x)) : 0;
    const column = cell && (await find(cell.column));
    return {
      ...place,
      x: first === undefined ? x : first + (x % 1),
      cell: cell && column !== undefined ? { row: cell.row, column } : undefined,
      widths,
    };
  }

  /** Names can be repeated: the same position comes first. */
  private async findColumn(
    { path }: Element,
    name: string,
    position: number
  ): Promise<number | undefined> {
    const find = async (start: number, end: number) => {
      const columns = await this.ask('columns', path, start, end);
      if (!columns.ok || columns.value.length === 0) return undefined;
      return columns.value.findIndex((column) => column.name.text === name);
    };
    if ((await find(position, position + 1)) === 0) return position;
    for (let start = 0; ; start += PAGE) {
      const found = await find(start, start + PAGE);
      if (found === undefined) return undefined;
      if (found >= 0) return start + found;
    }
  }

  /** The element with the same names, when the file has changed. */
  private async findAgain(before: Session, element: Element): Promise<Element | undefined> {
    let among = this.roots;
    let found: Element | undefined;
    for (const around of before.trail(element)) {
      const same = among.filter(({ name }) => name.text === around.name.text);
      found = same.find(({ path }) => path === around.path) ?? same[0];
      if (!found) return undefined;
      await this.load(found, before.children(around).length);
      among = this.children(found);
    }
    return found;
  }
}

/** The same place as before, when the table still has it. */
function placeIn({ rows, columns }: Table, before?: Place): Place {
  const cell = before?.cell;
  const isInside = cell && cell.row < rows && cell.column < columns;
  return { x: 0, y: 0, widths: new Map(), ...before, cell: isInside ? cell : undefined };
}

/** Without dimensions: one column, and at most a few attributes. */
function isVector(element: Element): boolean {
  return element.isTable && element.dim === null;
}

function hasLine(child: Element, parent: Element): boolean {
  if (child.role === 'column') return !isVector(child);
  if (child.role === 'attribute' && parent.isTable) return child.isTable && !isVector(child);
  return true;
}
