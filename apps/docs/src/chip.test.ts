import { expect, test } from 'bun:test';
import { CLOSED, GAP, offsets, progress, stretch } from './chip';

test('the chip is whole at 0 and open at 1, and its top stays in place', () => {
  expect(offsets(0, 9).map((offset, level) => offset + level * GAP)).toEqual(
    Array.from({ length: 9 }, (_, level) => level * CLOSED),
  );
  for (const offset of offsets(1, 9)) expect(offset).toBeCloseTo(0);
  for (let open = 0; open <= 1; open += 0.05) expect(offsets(open, 9)[0]).toBeCloseTo(0);
});

test('no layer passes another on the way, and none goes back', () => {
  let last = progress(0, 9);
  for (let open = 0; open <= 1; open += 0.01) {
    const places = offsets(open, 9).map((offset, level) => offset + level * GAP);
    for (let i = 1; i < 9; i++) expect(places[i] - places[i - 1]).toBeGreaterThanOrEqual(CLOSED - 1e-9);
    const now = progress(open, 9);
    for (const [i, share] of now.entries()) expect(share).toBeGreaterThanOrEqual(last[i]);
    last = now;
  }
});

test('a bridge ends at its two layers', () => {
  const [, , , scale, , shift] = (stretch(100, 150, -20, -50).match(/-?[\d.]+/g) ?? []).map(Number);
  expect(scale * 100 + shift).toBeCloseTo(80);
  expect(scale * 150 + shift).toBeCloseTo(100);
});
