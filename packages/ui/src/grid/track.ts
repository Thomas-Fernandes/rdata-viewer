import type { Axis } from './axis';

/** Firefox cannot scroll more than 17 million pixels, nor Chromium 33 million of the screen. */
const LONGEST = 16_000_000;
/** Close to both ends, the scrollbar moves as much as the table. */
const EDGE = 50_000;

/**
 * One direction of the grid. In a table that is too long for a scrollbar, small
 * moves stay exact, and only dragging the scrollbar goes further than it does.
 */
export class Track {
  /** The size of the screen. */
  view = 0;
  /** Where the scrollbar is, and whether it has to be put there. */
  bar = 0;
  isBarLate = true;

  constructor(
    readonly axis: Axis,
    /** Where the screen starts in the table, in pixels. */
    public position: number
  ) {}

  private get most(): number {
    return Math.max(0, this.axis.length - this.view);
  }

  /** What does not have to scroll is not at its end. */
  get isAtEnd(): boolean {
    return this.position > 0 && this.position >= this.most;
  }

  /** How far the scrollbar goes. */
  get mostBar(): number {
    return Math.min(this.most, LONGEST / Math.max(1, devicePixelRatio));
  }

  /** What is on the screen, even in part. */
  get visible(): [start: number, end: number] {
    const { axis, position, view } = this;
    const start = axis.at(position);
    return [start, Math.min(axis.count, axis.at(position + Math.max(0, view - 0.01)) + 1)];
  }

  goTo(position: number): void {
    this.position = Math.min(Math.max(0, position), this.most);
    this.settle();
  }

  /** Sizes are not whole numbers, and their sums are a little wrong. */
  isWhole(index: number): boolean {
    const start = this.axis.start(index) + 0.01;
    const end = start + this.axis.size(index) - 0.02;
    return start >= this.position && end <= this.position + this.view;
  }

  /** Moves as little as possible to show all of one row or column. */
  reveal(index: number): void {
    const start = this.axis.start(index);
    const end = start + this.axis.size(index);
    const isAllOver = start <= this.position && end >= this.position + this.view;
    if (!isAllOver) this.goTo(Math.min(start, Math.max(this.position, end - this.view)));
  }

  /** The user moved the scrollbar, by the wheel or by dragging it. Says if the table moves. */
  scroll(bar: number, isWheel: boolean): boolean {
    const move = bar - this.bar;
    const isAtEnd = bar < 1 || this.mostBar - bar < 1;
    // Zoomed browsers move it by one pixel on their own. The next move includes this one.
    if (move === 0 || (Math.abs(move) <= 1 && !isAtEnd)) return false;
    this.bar = bar;
    const isExact = isWheel || Math.abs(move) <= this.view;
    const isLong = this.most > this.mostBar;
    const position =
      isLong && isExact ? this.position + move : convert(bar, this.mostBar, this.most);
    // The browser rounds the scrollbar: without this, the last row is cut.
    this.position = this.most - position < 1 ? this.most : Math.max(0, position);
    const isStuck = bar < 1 ? this.position > 0 : this.mostBar - bar < 1 && position < this.most;
    if (isStuck) this.settle();
    return true;
  }

  /** Puts the scrollbar where the table is. */
  settle(): void {
    const bar = convert(this.position, this.most, this.mostBar);
    this.isBarLate ||= bar !== this.bar;
    this.bar = bar;
  }
}

/** Goes from a place in the table to one on the scrollbar, or back. */
function convert(at: number, from: number, to: number): number {
  if (from === to || at <= EDGE) return at;
  if (from - at <= EDGE) return to - (from - at);
  return EDGE + ((at - EDGE) * (to - 2 * EDGE)) / (from - 2 * EDGE);
}
