import { beforeEach, describe, expect, test, vi } from 'vitest';
import { Axis } from '../src/grid/axis';
import { move, type Spot } from '../src/grid/keys';
import { Track } from '../src/grid/track';

beforeEach(() => vi.stubGlobal('devicePixelRatio', 1));

describe('an axis', () => {
  const axis = new Axis(10_000_000, 20);
  axis.resize(7, 100);
  axis.resize(3, 5);

  test('places what it holds', () => {
    expect([0, 3, 4, 7, 8, 10_000_000].map((index) => axis.start(index))).toEqual([
      0, 60, 65, 125, 225, 200_000_065,
    ]);
    expect(axis.length).toBe(200_000_065);
    expect([3, 4].map((index) => axis.size(index))).toEqual([5, 20]);
  });

  test('finds what is at a pixel', () => {
    const found = [0, 59.9, 60, 64.9, 65, 224, 225, 200_000_064].map((pixel) => axis.at(pixel));
    expect(found).toEqual([0, 2, 3, 3, 4, 7, 8, 9_999_999]);
  });

  test('can be empty', () => {
    expect([new Axis(0, 20).length, new Axis(0, 20).at(0)]).toEqual([0, 0]);
  });
});

describe('a track', () => {
  function trackOf(count: number) {
    const track = new Track(new Axis(count, 20), 0);
    track.view = 500;
    return track;
  }

  test('follows the scrollbar when it is long enough', () => {
    const track = trackOf(1_000);
    track.scroll(12_345, false);
    expect(track.position).toBe(12_345);
    expect(track.visible).toEqual([617, 643]);
  });

  test('shows the last row, even when the browser rounds the scrollbar', () => {
    const track = trackOf(1_000);
    track.scroll(19_499.4, false);
    expect(track.position).toBe(19_500);
  });

  test('ignores the pixel that a zoomed browser adds, until the next move', () => {
    const track = trackOf(1_000);
    track.goTo(648);
    track.scroll(649, false);
    expect(track.position).toBe(648);
    track.scroll(650, true);
    expect(track.position).toBe(650);
  });

  test('goes everywhere when it is too long', () => {
    const track = trackOf(10_000_000);
    expect(track.mostBar).toBe(16_000_000);
    track.scroll(8_000_000, false);
    expect(track.position / 200_000_000).toBeCloseTo(0.5, 4);
    track.scroll(8_000_120, true);
    track.scroll(8_001_120, true);
    expect(track.position).toBeCloseTo(100_000_000 - 250 + 1_120, 0);
    track.scroll(16_000_000, false);
    expect(track.position).toBe(200_000_000 - 500);
  });

  test('follows the scrollbar exactly when it is close to an end', () => {
    const track = trackOf(10_000_000);
    track.scroll(10_000, false);
    expect(track.position).toBe(10_000);
    track.goTo(200_000_000);
    track.scroll(track.bar - 10_000, false);
    expect(track.position).toBe(200_000_000 - 500 - 10_000);
  });

  test('is never stopped by the end of the scrollbar', () => {
    const track = trackOf(10_000_000);
    track.goTo(1_000_000);
    track.scroll(0, true);
    expect(track.position).toBeGreaterThan(800_000);
    expect(track.bar).toBeGreaterThan(50_000);
    expect(track.isBarLate).toBe(true);
  });

  test('puts the scrollbar back to the same place', () => {
    const track = trackOf(10_000_000);
    for (const position of [0, 30_000, 1_000_000, 199_990_000, 200_000_000 - 500]) {
      track.goTo(position);
      const { bar } = track;
      track.scroll(8_000_000, false);
      track.scroll(bar, false);
      expect(track.position).toBeCloseTo(position, 3);
    }
  });

  test('moves as little as possible to show a row', () => {
    const track = trackOf(1_000);
    track.reveal(24);
    expect(track.position).toBe(0);
    track.reveal(25);
    expect(track.position).toBe(20);
    track.reveal(0);
    expect(track.position).toBe(0);
  });

  test('does not move when all of the screen is in one column', () => {
    const track = trackOf(1_000);
    track.axis.resize(2, 2_000);
    track.goTo(700);
    track.reveal(2);
    expect(track.position).toBe(700);
    track.goTo(20);
    track.reveal(2);
    expect(track.position).toBe(40);
  });
});

describe('a key', () => {
  const last = { row: 99, column: 9 };
  const alone = { ctrlKey: false, metaKey: false, altKey: false };
  const press = (key: string, modifiers = alone, from: Spot = { row: 50, column: 5 }) =>
    move({ key, ...modifiers }, from, 30, last);

  test.each([
    ['ArrowUp', [49, 5], [0, 5]],
    ['ArrowDown', [51, 5], [99, 5]],
    ['ArrowLeft', [50, 4], [50, 0]],
    ['ArrowRight', [50, 6], [50, 9]],
    ['Home', [50, 0], [0, 0]],
    ['End', [50, 9], [99, 9]],
    ['PageUp', [20, 5], undefined],
    ['PageDown', [80, 5], undefined],
    ['a', undefined, undefined],
  ])('%s', (key, near, far) => {
    const cell = (at?: number[]) => at && { row: at[0], column: at[1] };
    expect(press(key)).toEqual(cell(near));
    expect(press(key, { ...alone, ctrlKey: true })).toEqual(cell(far));
    // On macOS.
    expect(press(key, { ...alone, metaKey: true })).toEqual(cell(far));
  });

  test('with Alt stays there, or is for VS Code', () => {
    expect(press('ArrowDown', { ...alone, altKey: true })).toEqual({ row: 50, column: 5 });
    expect(press('ArrowLeft', { ...alone, altKey: true })).toBeUndefined();
  });

  test('stays in the table', () => {
    const corner = { row: 0, column: 0 };
    for (const key of ['ArrowLeft', 'PageUp']) {
      expect(press(key, alone, corner)).toEqual(corner);
    }
    for (const key of ['ArrowDown', 'ArrowRight', 'PageDown']) {
      expect(press(key, alone, last)).toEqual(last);
    }
  });

  test('goes to the headers from the first row, and back', () => {
    const [header, first] = [{ column: 5 }, { row: 0, column: 5 }];
    expect(press('ArrowUp', alone, first)).toEqual(header);
    expect(press('ArrowUp', alone, header)).toEqual(header);
    for (const key of ['PageUp', 'ArrowDown']) {
      expect(press(key, alone, header)).toEqual(key === 'PageUp' ? header : first);
    }
  });
});
