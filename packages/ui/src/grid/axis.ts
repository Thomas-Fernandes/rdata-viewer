/** Rows or columns, one after the other. Most of them have the usual size. */
export class Axis {
  private starts: { index: number; extra: number }[] | undefined;

  constructor(
    readonly count: number,
    readonly usual: number,
    private readonly sizes = new Map<number, number>()
  ) {}

  get length(): number {
    return this.start(this.count);
  }

  size(index: number): number {
    return this.sizes.get(index) ?? this.usual;
  }

  hasSize(index: number): boolean {
    return this.sizes.has(index);
  }

  resize(index: number, size: number): void {
    this.sizes.set(index, size);
    this.starts = undefined;
  }

  /** Where one starts, in pixels. */
  start(index: number): number {
    this.starts ??= this.addUp();
    const before = search(this.starts.length, (i) => (this.starts?.[i]?.index ?? 0) >= index);
    return index * this.usual + (this.starts[before - 1]?.extra ?? 0);
  }

  /** The one at this pixel. */
  at(position: number): number {
    return Math.max(0, search(this.count, (index) => this.start(index) > position) - 1);
  }

  /** A pixel, as a number of rows or columns. It stays true when their sizes change. */
  placeOf(position: number): number {
    const index = this.at(position);
    return index + (position - this.start(index)) / this.size(index);
  }

  /** Back to pixels. */
  positionOf(place: number): number {
    const index = Math.floor(place);
    return this.start(index) + (place - index) * this.size(index);
  }

  /** How much the sizes that are not usual add, from the first to each one. */
  private addUp() {
    let extra = 0;
    return [...this.sizes]
      .sort(([a], [b]) => a - b)
      .map(([index, size]) => {
        extra += size - this.usual;
        return { index, extra };
      });
  }
}

/** The first number that passes the test, when all those after it pass too. */
function search(count: number, passes: (index: number) => boolean): number {
  let [low, high] = [0, count];
  while (low < high) {
    const middle = Math.floor((low + high) / 2);
    if (passes(middle)) high = middle;
    else low = middle + 1;
  }
  return low;
}
