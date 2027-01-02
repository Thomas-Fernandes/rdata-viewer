import type {
  Answer,
  Code,
  Column,
  Element,
  Explorer,
  Failure,
  Filter,
  Questions,
  View,
} from '@rdata-viewer/engine';
import type { Cell, Place } from './grid/Grid';
import { Rows } from './rows';
import { isDataFrame, placeOf } from './words';

const AS_IN_FILE: View = { sort: null, filters: [] };

/** Where the user is in a table. Its rows are those of the view. */
export interface TablePlace extends Place {
  view: View;
  /** Those that were asked for since, until the rows of the last one come. */
  asked: View[];
  /** How many rows the view has. */
  rows: number;
  /** Those that were on the screen, and those of the view. */
  columns: Map<number, Column>;
  /** Some filters could not be used again. */
  hasLost?: boolean;
}

/** The one that was asked for last. */
export function wantedIn({ view, asked }: TablePlace): View {
  return asked.at(-1) ?? view;
}

/** What the right side shows. */
export type Screen = { element: Element } & (
  | { kind: 'table'; rows: Rows }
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
  private readonly places = new Map<Element, TablePlace>();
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

  /** A menu is open in its table. */
  get hasMenu(): boolean {
    const { failure, screen } = this;
    return !failure && screen?.kind === 'table' && screen.rows.menu !== undefined;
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

  /** The same place in another view: the selected cell stays on its row of the file. */
  async arrange(element: Element, place: TablePlace, view: View): Promise<Answer<TablePlace>> {
    const id = place.cell?.id;
    const answer = await this.ask('arrange', element.path, view, id ?? null);
    if (!answer.ok) return answer;
    const { cell } = place;
    // The user has selected another row since. Its question is quick.
    if (cell?.id !== id) return this.arrange(element, place, view);
    const { position, rows } = answer.value;
    const moved = cell && position !== null ? { ...cell, row: position } : undefined;
    return { ok: true, value: { ...place, cell: moved, view, asked: [], rows } };
  }

  /** The user comes back to this place, even in the next version of the file. */
  keep(element: Element, place: TablePlace): void {
    this.places.set(element, place);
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
    return element.children > 0;
  }

  /** The known elements under this one. */
  children({ path }: Element): Element[] {
    return this.inner.get(path) ?? [];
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
      const [table, place] = await Promise.all([
        this.ask('table', element.path),
        this.comeBack(element),
      ]);
      if (!table.ok) return { kind: 'failure', element, failure: table.failure };
      if (!place.ok) return { kind: 'failure', element, failure: place.failure };
      this.keep(element, place.value);
      const rows = new Rows(this, element, table.value, place.value, this.redraw);
      return { kind: 'table', element, rows };
    }
    if (element.isCode) {
      const code = await this.ask('code', element.path);
      if (!code.ok) return { kind: 'failure', element, failure: code.failure };
      return { kind: 'code', element, code: code.value };
    }
    const failure = await this.load(element);
    if (failure) return { kind: 'failure', element, failure };
    return { kind: this.children(element).length > 0 ? 'list' : 'nothing', element };
  }

  /** Where the user was in a table. A new version of the file may refuse the same view. */
  private async comeBack(element: Element): Promise<Answer<TablePlace>> {
    const start: TablePlace = {
      x: 0,
      y: 0,
      widths: new Map(),
      columns: new Map(),
      view: AS_IN_FILE,
      asked: [],
      rows: 0,
    };
    const place = this.places.get(element) ?? start;
    const wanted = wantedIn(place);
    for (const view of [wanted, { ...wanted, sort: null }]) {
      const same = await this.arrange(element, place, view);
      if (same.ok) return same;
    }
    const hasLost = place.hasLost || wanted.filters.length > 0;
    return this.arrange(element, { ...place, hasLost }, AS_IN_FILE);
  }

  /** Opens what was open, and gives what was shown. */
  private async restore(before: Session): Promise<Element | undefined> {
    for (const element of before.open.values()) {
      const same = await this.findAgain(before, element);
      if (!same) continue;
      this.open.set(same.path, same);
      await this.load(same);
    }
    for (const [element, place] of before.places) {
      const same = await this.findAgain(before, element);
      if (same) this.places.set(same, await this.follow(same, place));
    }
    // Or the nearest one above it that is still there.
    for (const element of before.current ? before.trail(before.current).reverse() : []) {
      const same = await this.findAgain(before, element);
      if (same) return same;
    }
    return undefined;
  }

  /** The same place, where the columns may have moved. */
  private async follow(element: Element, place: TablePlace): Promise<TablePlace> {
    const columns = new Map<number, Column>();
    const find = async (index: number | undefined, fits = (_old: Column, _now: Column) => true) => {
      const old = index !== undefined && place.columns.get(index);
      const found = old && (await this.findColumn(element, old.name.text, index));
      if (!found || !fits(old, found.column)) return undefined;
      columns.set(found.index, found.column);
      return found.index;
    };
    const { x, cell } = place;
    const { sort, filters } = wantedIn(place);
    const widths = new Map<number, number>();
    for (const [column, width] of place.widths) {
      const now = await find(column);
      if (now !== undefined) widths.set(now, width);
    }
    // At the start, the user also wants to see what comes before.
    const first = x > 0 ? await find(Math.floor(x)) : 0;
    const column = await find(cell?.column);
    const sorted = await find(sort?.column);
    const kept: Filter[] = [];
    for (const filter of filters) {
      const column = await find(filter.column, hasSameValues);
      if (column !== undefined) kept.push({ ...filter, column });
    }
    return {
      ...place,
      x: first === undefined ? x : first + (x % 1),
      widths,
      cell: cell && column !== undefined ? { ...cell, column } : undefined,
      header: await find(place.header),
      view: {
        sort: sort && sorted !== undefined ? { ...sort, column: sorted } : null,
        filters: kept,
      },
      asked: [],
      columns,
      hasLost: place.hasLost || kept.length < filters.length,
    };
  }

  /** Names can be repeated: the same position comes first. */
  private async findColumn(
    { path }: Element,
    name: string,
    position: number
  ): Promise<{ index: number; column: Column } | undefined> {
    const [same] = await this.columns(path, position, position + 1);
    if (same?.name.text === name) return { index: position, column: same };
    for (let start = 0; ; start += PAGE) {
      const columns = await this.columns(path, start, start + PAGE);
      if (columns.length === 0) return undefined;
      const found = columns.findIndex((column) => column.name.text === name);
      const column = columns[found];
      if (column) return { index: start + found, column };
    }
  }

  private async columns(path: string, start: number, end: number): Promise<Column[]> {
    const answer = await this.ask('columns', path, start, end);
    return answer.ok ? answer.value : [];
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

/** What was typed for the first one means the same for the other. */
function hasSameValues(a: Column, b: Column): boolean {
  return a.class.join() === b.class.join() && a.zone === b.zone && a.unit === b.unit;
}
