import { expect, test } from 'bun:test';
import { ARRIVE, END, momentAt, rest } from './intro';

const times = Array.from({ length: 200 }, (_, i) => (i / 199) * END);

test('the opening begins in the dark, in the middle of the window', () => {
  expect(momentAt(0)).toEqual({ wake: 0, rim: 0, surge: 1, core: 0, move: 0 });
});

test('the parts only ever come, and the processor only ever goes to its place', () => {
  for (const key of ['wake', 'move'] as const)
    for (const [i, time] of times.slice(1).entries())
      expect(momentAt(time)[key]).toBeGreaterThanOrEqual(momentAt(times[i])[key]);
});

test('the board is there and nearly in place when the text arrives, and nothing jumps at the end', () => {
  expect(momentAt(ARRIVE).wake).toBeGreaterThan(11.6);
  expect(momentAt(ARRIVE).move).toBeGreaterThan(0.75);
  const last = momentAt(END - 0.001);
  for (const key of ['rim', 'surge', 'core', 'move'] as const) expect(last[key]).toBeCloseTo(rest[key], 2);
  expect(momentAt(END)).toEqual(rest);
});
