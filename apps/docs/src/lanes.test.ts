import { expect, test } from 'bun:test';
import { bundle, draw, out, type Point, route } from './lanes';

/** Whether an upright piece of one lane and a level piece of the other meet. */
function cross(a: Point[], b: Point[]) {
  const pieces = (points: Point[]) => points.slice(1).map((end, i) => [points[i], end] as const);
  const meet = (upright: readonly [Point, Point], level: readonly [Point, Point]) =>
    upright[0][0] === upright[1][0] &&
    level[0][1] === level[1][1] &&
    Math.min(level[0][0], level[1][0]) <= upright[0][0] &&
    upright[0][0] <= Math.max(level[0][0], level[1][0]) &&
    Math.min(upright[0][1], upright[1][1]) <= level[0][1] &&
    level[0][1] <= Math.max(upright[0][1], upright[1][1]);
  return pieces(a).some((p) => pieces(b).some((q) => meet(p, q) || meet(q, p)));
}

const at = (xs: number[], y: number): Point[] => xs.map((x) => [x, y]);

test('lanes reach their ends and never cross', () => {
  const ways: Array<[from: number[], corridor: number, to: number[]]> = [
    [bundle(1000, 5, 8), 1000, [140, 390, 640, 890, 1130]],
    [[140, 390, 640, 890, 1130], 640, bundle(640, 5, 8)],
    [bundle(200, 4, 8), 1000, bundle(1000, 4, 8)],
    [[300, 308, 1008, 1016], 1000, [230, 640, 1000, 1050]],
    [bundle(320, 2, 6), 365, bundle(180, 2, 6)],
  ];
  for (const [from, corridor, to] of ways) {
    const lanes = route({ from: at(from, 0), to: at(to, 300), corridor, leave: 0, enter: 300, pitch: 8 });
    expect(lanes.map((lane) => lane.at(-1))).toEqual(at(to, 300));
    for (const [i, lane] of lanes.entries())
      for (const other of lanes.slice(i + 1)) expect(cross(lane, other)).toBe(false);
  }
});

test('corners are cut, and a straight lane stays straight', () => {
  expect(draw([[0, 0], [0, 50]], 10)).toBe('M0 0L0 50');
  expect(draw([[0, 0], [0, 50], [50, 50]], 10)).toBe('M0 0L0 40L10 50L50 50');
  // A short step to the side keeps its angle.
  expect(draw([[0, 0], [0, 50], [8, 50], [8, 90]], 10)).toBe('M0 0L0 46L4 50L4 50L8 54L8 90');
});

test('a lane follows the angle of the board until it turns down', () => {
  expect(out([[10, 20], [20, 40]], 40)).toEqual([[10, 20], [40, 80]]);
});
