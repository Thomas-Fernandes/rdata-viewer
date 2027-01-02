import type { Answer, Column, Failure, Row, Shown, View } from '@rdata-viewer/engine';
import type { Header, Source } from './grid/Grid';
import type { Screen, Session, TablePlace } from './session';
import { typeOf } from './words';

export type TableScreen = Extract<Screen, { kind: 'table' }>;

/** The rows of a table, in the order that the user wants. */
export class Rows {
  place: TablePlace;
  source: Source;
  /** Why the cells on the screen are empty. */
  failure: Failure | undefined;
  hasUnreadable = false;
  /** Why they are not in the last order that was asked for. */
  refusal: Failure | undefined;
  /** What has changed, for those who cannot see it. */
  news = '';
  private wanted: View;
  /** The column that was asked for last. */
  private name = '';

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

  /**
   * Smallest first, then largest first, then as in the file. The old rows stay until
   * the new ones are found, and only the last order is shown.
   */
  async sort(column: number, name: string): Promise<void> {
    const { isSorting, session } = this;
    const { element } = this.screen;
    const order = orderOf(this.wanted, column);
    const sort = order === 'descending' ? null : { column, isDown: order === 'ascending' };
    this.wanted = { ...this.wanted, sort };
    this.name = name;
    if (isSorting) return;
    this.redraw();
    while (this.isSorting) {
      const { wanted } = this;
      const answer = await session.arrange(element, this.place, wanted);
      if (wanted === this.wanted) this.turnTo(answer);
    }
    this.redraw();
  }

  private turnTo(answer: Answer<TablePlace>): void {
    this.refusal = answer.ok ? undefined : answer.failure;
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
    if (!sort) return 'In the order of the file';
    return `Sorted by ${this.name}, ${orderOf(this.wanted, sort.column)}`;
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

  private headerOf(column: Column, sort: Header['sort']): Header {
    const { element } = this.screen;
    const isVector = element.dim?.[1] === undefined;
    return {
      // A vector is a table of one column, without a name.
      name: isVector ? { text: this.session.nameOf(element), state: 'value' } : column.name,
      type: { text: typeOf(column), state: column.isStored ? 'stored' : 'value' },
      label: column.label,
      isNumber: column.isNumber,
      canSort: column.canSort,
      sort,
    };
  }
}

function orderOf({ sort }: View, column: number): Header['sort'] {
  if (sort?.column !== column) return undefined;
  return sort.isDown ? 'descending' : 'ascending';
}

/** The engine says once for a whole column that its values are those of the file. */
export function mark(cell: Shown, column: Column | undefined): Shown {
  return column?.isStored && cell.state === 'value' ? { ...cell, state: 'stored' } : cell;
}
