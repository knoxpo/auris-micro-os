/** The ways of the lanes between the panels of the home page, as on a circuit board. */
export type Point = [x: number, y: number];

/** Lanes side by side, around a middle. */
export const bundle = (middle: number, count: number, pitch: number) =>
  Array.from({ length: count }, (_, i) => middle + (i - (count - 1) / 2) * pitch);

export interface Way {
  /** Where each lane begins and ends, from left to right. */
  from: Point[];
  to: Point[];
  /** Where the lanes run down side by side. */
  corridor: number;
  /** The lower edge of the panel above, and the upper edge of the panel below. */
  leave: number;
  enter: number;
  pitch: number;
}

/** How far the first lane keeps from the panel that it runs along. */
const LEAVE = 26;
const ENTER = 11;

/**
 * One lane for each start: down, across to the corridor, down, across to its end, and down.
 * Of the lanes that go the same way, the one that goes past the others turns last. So none cross.
 */
export function route({ from, to, corridor, leave, enter, pitch }: Way): Point[][] {
  const count = from.length;
  const middle = bundle(corridor, count, pitch);
  const turn = (i: number, start: number, end: number) => (end > start ? count - 1 - i : i);
  return from.map(([x, y], i) => {
    const [endX, endY] = to[i];
    const first = leave + LEAVE + turn(i, x, middle[i]) * pitch;
    const second = enter - ENTER - (count - 1 - turn(i, middle[i], endX)) * pitch;
    const points: Point[] = [[x, y]];
    if (x !== middle[i]) points.push([x, first], [middle[i], first]);
    if (endX !== middle[i]) points.push([middle[i], second], [endX, second]);
    points.push([endX, endY]);
    return points;
  });
}

/** Where a pin of the circuit is in the picture, and a second point on the way out of it. */
export type Outlet = [pin: Point, beyond: Point];

/** What the circuit and the lanes below it share. */
export interface Outlets {
  /** With the circuit at rest: the lanes are laid out for this. Null without a circuit. */
  rest: Outlet[] | null;
  /** As it is drawn now. It tilts a little with the pointer. */
  now: Outlet[];
  /** Called after each change of the above. */
  changed?: () => void;
}

/** From a pin along the angle of the board, to where the lane turns down at `x`. */
export function out([[px, py], [bx, by]]: Outlet, x: number): Point[] {
  return [[px, py], [x, py + ((by - py) * (x - px)) / (bx - px)]];
}

/** The path through the points, with its corners cut at 45 degrees. */
export function draw(points: Point[], size: number): string {
  const far = ([x, y]: Point, [ox, oy]: Point) => Math.hypot(ox - x, oy - y);
  const all = points.flatMap((point, i) => {
    if (i === 0 || i === points.length - 1) return [point];
    const sides = [points[i - 1], points[i + 1]];
    const cut = Math.min(size, ...sides.map((side) => far(point, side) / 2));
    return sides.map((side): Point => {
      const share = cut / (far(point, side) || 1);
      return [point[0] + (side[0] - point[0]) * share, point[1] + (side[1] - point[1]) * share];
    });
  });
  return `M${all.map((point) => point.map((value) => Math.round(value * 10) / 10).join(' ')).join('L')}`;
}
