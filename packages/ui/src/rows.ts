import type { Answer, Column, Failure, Row, Shown, View } from '@rdata-viewer/engine';
import type { Header, Source } from './grid/Grid';
import type { Screen, Session, TablePlace } from './session';
import { adviceOf, typeOf } from './words';

export type Order = Header['sort'];
export type TableScreen = Extract<Screen, { kind: 'table' }>;

/** The rows of a table, in the order that the user wants. */
export class Rows {
  place: TablePlace;
  source: Source;
  /** Why the cells on the screen are empty. */
  failure: Failure | undefined;
  hasUnreadable = false;
  /** Why they are not in the last order that was asked for. */
  refusal: string | undefined;
  /** What has changed, for those who cannot see it. */
  news = '';
  /** Those that were on the screen. */
  readonly columns = new Map<number, Column>();
  private wanted: View;

  constructor(
    private readonly session: Session,
    private readonly screen: TableScreen,
    private readonly redraw: () => void
  ) {
    this.place = screen.place;
    this.wanted = this.place.view;
    this.source = this.sourceOf(this.wanted);
  }

  get isSorting(): boolean {
    return this.wanted !== this.place.view;
  }

  /** The order that was asked for last: the screen may not show it yet. */
  orderOf(column: number): Order {
    return orderOf(this.wanted, column);
  }

  /** Smallest first, then largest first, then as in the file. */
  turn(column: number): void {
    const order = this.orderOf(column);
    if (order === 'descending') this.sort(column, undefined);
    else this.sort(column, order ? 'descending' : 'ascending');
  }

  /**
   * Without an order, the rows are as in the file. The old ones stay until the new ones
   * are found, and only the last order is shown.
   */
  async sort(column: number, order: Order): Promise<void> {
    const { isSorting, session } = this;
    const { element } = this.screen;
    const sort = order ? { column, isDown: order === 'descending' } : null;
    this.wanted = { ...this.wanted, sort };
    this.redraw();
    if (isSorting) return;
    while (this.isSorting) {
      const { wanted } = this;
      const answer = await session.arrange(element, this.place, wanted);
      if (wanted === this.wanted) this.turnTo(answer);
    }
    this.redraw();
  }

  private turnTo(answer: Answer<TablePlace>): void {
    this.refusal = answer.ok ? undefined : `The order has not changed. ${adviceOf(answer.failure)}`;
    if (answer.ok) {
      this.place = { ...answer.value, y: 0 };
      this.source = this.sourceOf(this.wanted);
      this.news = this.describe();
      this.session.keep(this.screen.element, this.place);
    } else {
      this.wanted = this.place.view;
    }
  }

  private describe(): string {
    const { sort } = this.wanted;
    const column = sort && this.columns.get(sort.column);
    if (!column) return 'In the order of the file';
    return `Sorted by ${this.nameOf(column).text}, ${this.orderOf(sort.column)}`;
  }

  private sourceOf(view: View): Source {
    const { session } = this;
    const { element, table } = this.screen;
    return {
      rowCount: table.rows,
      columnCount: table.columns,
      read: async ({ top, bottom, left, right }) => {
        const [columns, rows] = await Promise.all([
          session.ask('columns', element.path, left, right),
          session.ask('rows', element.path, top, bottom, left, right, view),
        ]);
        if (!columns.ok) return this.report(columns.failure);
        const read = rows.ok ? rows.value : [];
        this.report(rows.ok ? undefined : rows.failure, read);
        for (const [i, column] of columns.value.entries()) this.columns.set(left + i, column);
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
    const { element } = this.screen;
    if (element.dim?.[1] !== undefined) return column.name;
    return { text: this.session.nameOf(element), state: 'value' };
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

/** The engine says once for a whole column that its values are those of the file. */
export function mark(cell: Shown, column: Column | undefined): Shown {
  return column?.isStored && cell.state === 'value' ? { ...cell, state: 'stored' } : cell;
}
