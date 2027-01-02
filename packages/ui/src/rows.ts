import type {
  Answer,
  Column,
  Element,
  Failure,
  Filter,
  Listed,
  Row,
  Shown,
  Table,
  Values,
  View,
  WrongBounds,
} from '@rdata-viewer/engine';
import type { Header, Source } from './grid/Grid';
import type { Session, TablePlace } from './session';
import { adviceOf, rowsOf, typeOf } from './words';

export type Order = Header['sort'];

/** Columns in one question. */
const MOST = 10_000;

/** The menu of a column, under the button that opened it. */
export interface Opened {
  /** Without one, the user has to choose it. */
  column: number | undefined;
  button: HTMLElement;
}

/** The rows of a table that the user wants, in their order. */
export class Rows {
  source: Source;
  /** Why the cells on the screen are empty. */
  failure: Failure | undefined;
  hasUnreadable = false;
  /** What the user has typed that cannot be read, until the filters change. */
  wrong: WrongBounds | undefined;
  /** What has changed, for those who cannot see it. */
  news = '';
  menu: Opened | undefined;
  private wanted: View;
  private refused: { failure: Failure; wrong?: WrongBounds } | undefined;

  constructor(
    private readonly session: Session,
    readonly element: Element,
    readonly table: Table,
    public place: TablePlace,
    private readonly redraw: () => void
  ) {
    this.wanted = place.view;
    this.source = this.sourceOf(place);
  }

  get isLate(): boolean {
    return this.wanted !== this.place.view;
  }

  /** Why they are not those that were asked for last. The menu says itself what is wrong in it. */
  get refusal(): string | undefined {
    const { refused, menu } = this;
    if (!refused || (menu && refused.wrong)) return undefined;
    return `The rows have not changed. ${adviceOf(refused.failure)}`;
  }

  /** The order that was asked for last: the screen may not show it yet. */
  orderOf(column: number): Order {
    return orderOf(this.wanted, column);
  }

  /** The filter that was asked for last. */
  filterOf(column: number): Filter {
    return this.wanted.filters.find((filter) => filter.column === column) ?? keepAll(column);
  }

  /** Smallest first, then largest first, then as in the file. */
  turn(column: number): void {
    const order = this.orderOf(column);
    if (order === 'descending') this.sort(column, undefined);
    else this.sort(column, order ? 'descending' : 'ascending');
  }

  /** Without an order, the rows are as in the file. */
  sort(column: number, order: Order): void {
    const sort = order ? { column, isDown: order === 'descending' } : null;
    this.look({ ...this.wanted, sort });
  }

  /** In the place of the one of the same column. */
  filter(filter: Filter): void {
    const { filters } = this.wanted;
    const isNew = filters.every(({ column }) => column !== filter.column);
    const all = (isNew ? [...filters, filter] : filters).map((old) =>
      old.column === filter.column ? filter : old
    );
    this.look({ ...this.wanted, filters: all.filter(isUseful) });
  }

  clearFilters(): void {
    this.look({ ...this.wanted, filters: [] });
  }

  openMenu(menu: Opened): void {
    this.menu = menu;
    // What was typed is not there any more.
    if (this.wrong) this.wrong = this.refused = undefined;
    this.redraw();
  }

  /** The browser says it late: another menu may be open. */
  closeMenu(menu: Opened): void {
    if (this.menu === menu) this.menu = undefined;
    this.redraw();
  }

  async allColumns(): Promise<Answer<Column[]>> {
    const all: Column[] = [];
    while (all.length < this.table.columns) {
      const start = all.length;
      const answer = await this.session.ask('columns', this.element.path, start, start + MOST);
      if (!answer.ok) return answer;
      all.push(...answer.value);
    }
    return { ok: true, value: all };
  }

  /** What a column holds in the whole file, with the list of those that contain `find`. */
  valuesOf(column: number, find: string): Promise<Answer<Values>> {
    return this.session.ask('values', this.element.path, column, find);
  }

  /** The values that contain a text, if they all fit in a list. */
  async valuesWith(column: number, text: string): Promise<Listed['text'][] | undefined> {
    const answer = await this.valuesOf(column, text);
    const list = answer.ok ? answer.value.list : undefined;
    return list && list.values.length === list.total
      ? list.values.map((value) => value.text)
      : undefined;
  }

  /** The old rows stay until the new ones are found, and only the last view is shown. */
  private async look(view: View): Promise<void> {
    const { isLate, session, element } = this;
    this.wanted = view;
    this.redraw();
    if (isLate) return;
    while (this.isLate) {
      const { wanted } = this;
      const answer = await session.arrange(element, this.place, wanted);
      if (wanted !== this.wanted) continue;
      this.refused = answer.ok ? undefined : answer;
      if (wanted.filters !== this.place.view.filters) this.wrong = answer.wrong;
      if (answer.ok) this.turnTo(answer.value);
      else this.wanted = this.place.view;
    }
    this.redraw();
  }

  private turnTo(place: TablePlace): void {
    const isSort = this.place.view.filters === place.view.filters;
    this.place = { ...place, y: 0, hasLost: false };
    this.source = this.sourceOf(this.place);
    this.news = isSort ? this.describeOrder() : rowsOf(this.element, this.table, place.rows);
    this.session.keep(this.element, this.place);
  }

  private describeOrder(): string {
    const { sort } = this.place.view;
    const column = sort && this.place.columns.get(sort.column);
    if (!column) return 'In the order of the file';
    return `Sorted by ${this.nameOf(column).text}, ${this.orderOf(sort.column)}`;
  }

  private sourceOf({ view, rows: rowCount, columns: known }: TablePlace): Source {
    const { session, element, table } = this;
    return {
      rowCount,
      columnCount: table.columns,
      read: async ({ top, bottom, left, right }) => {
        const [columns, rows] = await Promise.all([
          session.ask('columns', element.path, left, right),
          session.ask('rows', element.path, top, bottom, left, right, view),
        ]);
        if (!columns.ok) return this.report(columns.failure);
        const read = rows.ok ? rows.value : [];
        this.report(rows.ok ? undefined : rows.failure, read);
        for (const [i, column] of columns.value.entries()) known.set(left + i, column);
        return {
          headers: columns.value.map((column, i) => this.headerOf(column, orderOf(view, left + i))),
          rows: read.map(({ row, name, cells }) => ({
            id: row,
            name,
            cells: cells.map((cell, i) => mark(cell, columns.value[i])),
          })),
        };
      },
    };
  }

  /** What the last answer says about the cells. */
  private report(failure: Failure | undefined, rows: Row[] = []): undefined {
    const { hasUnreadable } = this;
    const isUnreadable = ({ state }: Shown) => state === 'unreadable';
    this.hasUnreadable ||= rows.some(({ cells }) => cells.some(isUnreadable));
    if (failure === this.failure && hasUnreadable === this.hasUnreadable) return;
    this.failure = failure;
    this.redraw();
  }

  /** A vector is a table of one column, without a name. */
  nameOf(column: Column): Shown {
    if (this.element.dim?.[1] !== undefined) return column.name;
    return { text: this.session.nameOf(this.element), state: 'value' };
  }

  private headerOf(column: Column, sort: Order): Header {
    return {
      name: this.nameOf(column),
      type: { text: typeOf(column), state: column.isStored ? 'stored' : 'value' },
      label: column.label,
      isNumber: column.isNumber,
      canSort: column.canSort,
      sort,
    };
  }
}

function orderOf({ sort }: View, column: number): Order {
  if (sort?.column !== column) return undefined;
  return sort.isDown ? 'descending' : 'ascending';
}

export function keepAll(column: number): Filter {
  return { column, test: null, keepsValues: true, keepsMissing: true };
}

function isUseful({ test, keepsValues, keepsMissing }: Filter): boolean {
  return test !== null || !keepsValues || !keepsMissing;
}

/** The engine says once for a whole column that its values are those of the file. */
export function mark(cell: Shown, column: Column | undefined): Shown {
  return column?.isStored && cell.state === 'value' ? { ...cell, state: 'stored' } : cell;
}
