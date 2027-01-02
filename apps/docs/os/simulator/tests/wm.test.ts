import { expect, test } from 'bun:test';
import { clamp, type Edge, fits, MIN, type Rect, resize, slot, snapAt, snaps } from '../src/core/wm.ts';

const screen = { width: 1440, height: 900 };
const area: Rect = { x: 8, y: 32, width: 1424, height: 778 };
const inside = (r: Rect) => r.x >= area.x && r.y >= area.y && r.x + r.width <= area.x + area.width && r.y + r.height <= area.y + area.height;

test('slots stay inside the work area and opposite slots do not touch', () => {
  for (const snap of snaps) expect(inside(slot(snap, area))).toBe(true);
  expect(slot('right', area).x - slot('left', area).x - slot('left', area).width).toBe(8);
  expect(fits('top-left', { ...area, height: 400 })).toBe(false);
});

test('edges and corners offer a slot, the middle does not, and leaving needs more distance', () => {
  expect(snapAt({ x: 5, y: 450 }, screen, area, null)).toBe('left');
  expect(snapAt({ x: 1438, y: 20 }, screen, area, null)).toBe('top-right');
  expect(snapAt({ x: 700, y: 10 }, screen, area, null)).toBe('full');
  expect(snapAt({ x: 700, y: 450 }, screen, area, null)).toBeNull();
  expect(snapAt({ x: 30, y: 450 }, screen, area, null)).toBeNull();
  expect(snapAt({ x: 30, y: 450 }, screen, area, 'left')).toBe('left');
  expect(snapAt({ x: 5, y: 20 }, screen, { ...area, height: 400 }, null)).toBe('left');
});

test('a window dragged anywhere, or on a shrunken screen, keeps its controls reachable', () => {
  for (const [x, y] of [[-9999, -9999], [9999, 9999], [-9999, 9999], [300, 200]] as const)
    for (const small of [area, { ...area, width: 700, height: 300 }]) {
      const r = clamp({ x, y, width: 900, height: 600 }, small);
      expect(r.x >= small.x && r.x + 200 <= small.x + small.width && r.y >= small.y && r.y + 56 <= small.y + small.height).toBe(true);
    }
});

test('resizing holds the opposite edge, the minimum and the work area', () => {
  const start: Rect = { x: 200, y: 100, width: 600, height: 400 };
  for (const edge of ['n', 's', 'e', 'w', 'ne', 'nw', 'se', 'sw'] as Edge[])
    for (const d of [-5000, -40, 40, 5000]) {
      const r = resize(start, edge, d, d, area);
      expect(inside(r) && r.width >= MIN.width && r.height >= MIN.height).toBe(true);
      if (edge.includes('w')) expect(r.x + r.width).toBe(800);
      if (edge.includes('n')) expect(r.y + r.height).toBe(500);
      if (edge.includes('e')) expect(r.x).toBe(200);
      if (edge.includes('s')) expect(r.y).toBe(100);
    }
});

test('pulling the lower edge of a window that hangs below the work area does not shorten it', () => {
  const area = { x: 8, y: 32, width: 1424, height: 786 };
  expect(resize({ x: 40, y: 292, width: 900, height: 582 }, 's', 0, 1, area).height).toBe(582);
});
