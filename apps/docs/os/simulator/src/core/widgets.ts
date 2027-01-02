export type WidgetSize = 'small' | 'medium' | 'large';
export interface Cell { x: number; y: number; w: number; h: number }
/** `free`: widgets keep the place they were given, counted from the right edge. Otherwise they flow in order. */
export interface Grid { cols: number; rows: number; free: boolean }
export interface Placeable { id: number; size: WidgetSize; /** Columns to its right, and rows above it. */ at?: { right: number; y: number }; /** Page of a phone's home screen, from 0. Other screens have one. */ page?: number }

const spans: Record<WidgetSize, [number, number]> = { small: [1, 1], medium: [2, 1], large: [2, 2] };
const fits = (c: Cell, taken: Cell[], { cols, rows }: Grid) => c.x >= 0 && c.y >= 0 && c.x + c.w <= cols && c.y + c.h <= rows
  && !taken.some((t) => c.x < t.x + t.w && t.x < c.x + c.w && c.y < t.y + t.h && t.y < c.y + c.h);

function nearest(want: Cell, taken: Cell[], grid: Grid): Cell | undefined {
  let best: Cell | undefined;
  let far = Infinity;
  for (let y = 0; y < grid.rows; y++) for (let x = 0; x < grid.cols; x++) {
    const away = Math.hypot(x - want.x, y - want.y);
    if (away < far && fits({ ...want, x, y }, taken, grid)) { best = { ...want, x, y }; far = away; }
  }
  return best;
}

/** The first gap, filling columns in pairs: from the left on a phone, from the right on a desktop. */
function first([w, h]: [number, number], taken: Cell[], grid: Grid, after: number): Cell | undefined {
  for (let pair = 0; pair < grid.cols; pair += 2) {
    const from = grid.free ? grid.cols - 2 - pair : pair;
    for (let y = 0; y < grid.rows; y++) for (let i = 0; i <= 2 - w; i++) if (y * 2 + i > after && fits({ x: from + i, y, w, h }, taken, grid)) return { x: from + i, y, w, h };
  }
  return undefined;
}

/** Where each widget goes. One that has no room is left out, and comes back when there is. */
export function arrange(list: readonly Placeable[], grid: Grid): Map<number, Cell> {
  const cells = new Map<number, Cell>();
  const set = (id: number, cell: Cell | undefined) => { if (cell) cells.set(id, cell); };
  const placed = (w: Placeable) => grid.free && !!w.at;
  for (const { id, size, at } of list.filter(placed)) {
    const [w, h] = spans[size];
    set(id, nearest({ x: grid.cols - at!.right - w, y: at!.y, w, h }, [...cells.values()], grid));
  }
  // On a phone the order you see is the order of the list, even if that leaves a gap. Then every move shows.
  let after = -1;
  for (const w of list) if (!placed(w)) {
    const cell = first(spans[w.size], [...cells.values()], grid, after);
    set(w.id, cell);
    if (cell && !grid.free) after = cell.y * 2 + cell.x;
  }
  return cells;
}

/** Puts one widget as near as possible to a cell, perhaps in a new size, and pins the others where they are. Null when it cannot fit. */
export function put<T extends Placeable>(list: readonly T[], id: number, to: { x: number; y: number }, size: WidgetSize, grid: Grid): T[] | null {
  const cells = arrange(list, grid);
  cells.delete(id);
  const [w, h] = spans[size];
  const spot = nearest({ ...to, w, h }, [...cells.values()], grid);
  if (!spot) return null;
  cells.set(id, spot);
  return list.map((item) => {
    const cell = cells.get(item.id);
    return { ...item, size: item.id === id ? size : item.size, ...(cell && { at: { right: grid.cols - cell.x - cell.w, y: cell.y } }) };
  });
}

/** One step in a direction, jumping over what is in the way. Null at the edge. */
export function step<T extends Placeable>(list: readonly T[], id: number, dx: number, dy: number, grid: Grid): T[] | null {
  const cells = arrange(list, grid);
  const from = cells.get(id);
  cells.delete(id);
  for (let n = 1; from && n < Math.max(grid.cols, grid.rows); n++) {
    const to = { ...from, x: from.x + dx * n, y: from.y + dy * n };
    if (fits(to, [...cells.values()], grid)) return put(list, id, to, list.find((w) => w.id === id)!.size, grid);
  }
  return null;
}

export const pageOf = (w: Placeable) => w.page ?? 0;
/** How many pages have something on them. The first one always counts, for it has the clock and the apps. */
export const pagesOf = (list: readonly Placeable[]) => Math.max(0, ...list.map(pageOf)) + 1;
/** Pages that became empty close up. */
export function tidy<T extends Placeable>(list: readonly T[]): T[] {
  const used = [...new Set([0, ...list.map(pageOf)])].sort((a, b) => a - b);
  return list.map((w) => ({ ...w, page: used.indexOf(pageOf(w)) }));
}
/** On a phone: to another page, as the last one there, or to the place of a neighbour. */
export function shift<T extends Placeable>(list: readonly T[], id: number, to: { page: number } | { before: number }): T[] {
  const one = list.find((w) => w.id === id)!;
  const rest = list.filter((w) => w.id !== id);
  if ('page' in to) return [...rest, { ...one, page: to.page }];
  // Counted with itself still in the list, it lands before or behind, depending on where it comes from.
  const at = list.findIndex((w) => w.id === to.before);
  return rest.toSpliced(at, 0, { ...one, page: pageOf(list[at]!) });
}
