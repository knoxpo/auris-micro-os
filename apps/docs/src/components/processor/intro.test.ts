import { expect, test } from 'bun:test';
import { ARRIVE, END, LEAD, momentAt, parts, rest } from './intro';
import { CHANGE, LANDED, markAt } from './intro-mark';
import { drawing } from '@/components/logo';

const times = Array.from({ length: 200 }, (_, i) => (i / 199) * END);

test('the opening begins empty, in the middle of the window', () => {
  const first = momentAt(0);
  for (const part of parts) expect(first[part]).toBe(0);
  expect(first).toMatchObject({ surge: 1, core: 0, move: 0 });
});

test('the parts only ever come, and the processor only ever goes to its place', () => {
  for (const key of [...parts, 'move'] as const)
    for (const [i, time] of times.slice(1).entries())
      expect(momentAt(time)[key]).toBeGreaterThanOrEqual(momentAt(times[i])[key]);
});

test('the rim comes first, then the threads, the silicon, the pins and the paths of the board', () => {
  const order = ['rim', 'threads', 'die', 'pins', 'lines', 'parts'] as const;
  const begins = order.map((part) => times.findIndex((time) => momentAt(time)[part] > 0));
  expect(begins).toEqual([...begins].sort((a, b) => a - b));
  expect(new Set(begins).size).toBe(order.length);
});

test('every part is there and nearly in place when the text arrives, and nothing jumps at the end', () => {
  for (const part of parts) expect(momentAt(ARRIVE)[part]).toBe(1);
  expect(momentAt(ARRIVE).move).toBeGreaterThan(0.75);
  const last = momentAt(END - 0.001);
  for (const key of ['surge', 'core', 'move'] as const) expect(last[key]).toBeCloseTo(rest[key], 2);
  expect(momentAt(END)).toEqual(rest);
});

const numbers = (path = '') => (path.match(/-?[\d.]+/g) ?? []).map(Number);

test('the glyph of the opening is the exact mark before it becomes the processor', () => {
  for (const time of [LANDED, CHANGE]) {
    const mark = markAt(time);
    expect(mark).toMatchObject({ shell: 1, eye: 1, line: 0 });
    // The brand writes H and V, which leave out one number. Curves are the same in both.
    const curves = (path: string) => path.match(/C[^A-Z]+/g)?.map((curve) => numbers(curve));
    expect(curves(`${mark?.outer} ${mark?.hole}`)).toEqual(curves(drawing.shell));
    expect(curves(mark?.core ?? '')).toEqual(curves(drawing.core));
  }
});

test('the glyph keeps its commands, never jumps after the corner broke off, and makes way', () => {
  const step = 0.01;
  let before = markAt(0.61);
  for (let time = 0.62; time < LEAD + 1.6; time += step) {
    const mark = markAt(time);
    for (const key of ['outer', 'hole', 'core'] as const) {
      const [was, is] = [numbers(before?.[key]), numbers(mark?.[key])];
      expect(is.length).toBe(was.length);
      expect(Math.max(...is.map((x, i) => Math.abs(x - was[i])))).toBeLessThan(8);
    }
    before = mark;
  }
  expect(markAt(LEAD + 1.6)).toBeUndefined();
  expect(momentAt(LEAD)).toMatchObject({ rim: 0, die: 0, move: 0 });
});
