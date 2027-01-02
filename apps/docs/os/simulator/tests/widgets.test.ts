import { expect, test } from 'bun:test';
import { arrange, type Placeable, put, step } from '../src/core/widgets.ts';

const desktop = { cols: 7, rows: 4, free: true };
const list: Placeable[] = [{ id: 1, size: 'small' }, { id: 2, size: 'small' }, { id: 3, size: 'medium' }, { id: 4, size: 'large' }];
const at = (l: readonly Placeable[], id: number, grid = desktop) => { const c = arrange(l, grid).get(id); return c && [c.x, c.y]; };

test('widgets flow from the left on a phone and from the right on a desktop', () => {
  const phone = { cols: 2, rows: 40, free: false };
  expect([1, 2, 3, 4].map((id) => at(list, id, phone))).toEqual([[0, 0], [1, 0], [0, 1], [0, 2]]);
  // Never back into a gap: a phone shows the order of the list.
  const gap: Placeable[] = [{ id: 1, size: 'small' }, { id: 3, size: 'medium' }, { id: 2, size: 'small' }];
  expect([1, 3, 2].map((id) => at(gap, id, phone))).toEqual([[0, 0], [0, 1], [0, 2]]);
  expect([1, 2, 3, 4].map((id) => at(list, id))).toEqual([[5, 0], [6, 0], [5, 1], [5, 2]]);
});

test('moving one pins the others, and never overlaps', () => {
  const moved = put(list, 1, { x: 0, y: 3 }, 'small', desktop)!;
  expect([1, 2, 3].map((id) => at(moved, id))).toEqual([[0, 3], [6, 0], [5, 1]]);
  // On top of another: lands beside it.
  const beside = put(list, 1, { x: 5, y: 2 }, 'small', desktop)!;
  expect(at(beside, 1)).toEqual([4, 2]);
  expect(at(beside, 4)).toEqual([5, 2]);
  // Places count from the right, so a narrower screen keeps them in view.
  expect(at(moved, 2, { ...desktop, cols: 5 })).toEqual([4, 0]);
  expect(arrange(moved, { ...desktop, cols: 5 }).size).toBe(4);
});

test('a step jumps over neighbours and stops at the edge', () => {
  expect(at(step(list, 2, -1, 0, desktop)!, 2)).toEqual([4, 0]);
  expect(step(list, 2, 1, 0, desktop)).toBeNull();
});

test('no room leaves a widget out, and refuses a larger size', () => {
  const tiny = { cols: 2, rows: 2, free: true };
  expect(arrange(list, tiny).has(4)).toBe(false);
  expect(put(list, 1, { x: 0, y: 0 }, 'large', tiny)).toBeNull();
});
