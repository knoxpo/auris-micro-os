import { expect, test } from 'bun:test';
import { ARRIVE, END, momentAt, parts, rest } from './intro';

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
