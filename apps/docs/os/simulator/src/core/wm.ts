export type Mode = 'compact' | 'medium' | 'expanded';
export interface Size { width: number; height: number }
export interface Insets { top: number; right: number; bottom: number; left: number }
export interface Rect extends Size { x: number; y: number }

/** The layout for a size. A phone on its side is still a phone. */
export const modeFor = ({ width, height }: Size): Mode =>
  width < 600 || height < 480 ? 'compact' : width < 1024 || height < 540 ? 'medium' : 'expanded';

/** Screens offered by the device selector. */
export const devices = {
  expanded: { label: 'Desktop', width: 1440, height: 900 },
  medium: { label: 'Tablet', width: 834, height: 1194 },
  compact: { label: 'Phone', width: 390, height: 844 },
} as const satisfies Record<Mode, Size & { label: string }>;

/** Space between windows, and between a window and the edge of the work area. */
export const GAP = 8;
export const MIN: Size = { width: 380, height: 300 };

export const snaps = ['full', 'left', 'right', 'top-left', 'top-right', 'bottom-left', 'bottom-right'] as const;
export type Snap = (typeof snaps)[number];
export type Edge = 'n' | 's' | 'e' | 'w' | 'ne' | 'nw' | 'se' | 'sw';

const between = (value: number, low: number, high: number) => Math.max(low, Math.min(value, Math.max(low, high)));

/** The rectangle a snapped window fills. */
export function slot(snap: Snap, area: Rect): Rect {
  if (snap === 'full') return area;
  const [width, height] = [(area.width - GAP) / 2, (area.height - GAP) / 2];
  return {
    x: area.x + (snap.endsWith('right') ? width + GAP : 0),
    y: area.y + (snap.startsWith('bottom') ? height + GAP : 0),
    width, height: snap.includes('-') ? height : area.height,
  };
}
export const fits = (snap: Snap, area: Rect) => {
  const { width, height } = slot(snap, area);
  return width >= MIN.width && height >= MIN.height;
};

/**
 * The slot a dragged window would take with the pointer here, or null. Distances are from the screen, not the work area.
 * Leaving a slot takes more distance than entering it, so the preview does not flicker.
 */
export function snapAt({ x, y }: { x: number; y: number }, screen: Size, area: Rect, now: Snap | null): Snap | null {
  const reach = now ? 40 : 14;
  const side = x < reach ? 'left' : x > screen.width - reach ? 'right' : null;
  if (!side) return y < area.y - (now === 'full' ? -24 : 4) ? 'full' : null;
  const corner = y < screen.height * 0.22 ? 'top' : y > screen.height * 0.78 ? 'bottom' : null;
  const quarter = corner && (`${corner}-${side}` as const);
  return quarter && fits(quarter, area) ? quarter : side;
}

/** Keeps a floating window usable: its controls, at the top left, can never leave the work area. */
export function clamp(rect: Rect, area: Rect): Rect {
  const width = between(rect.width, Math.min(MIN.width, area.width), area.width);
  const height = between(rect.height, Math.min(MIN.height, area.height), area.height);
  return {
    x: between(rect.x, area.x, area.x + area.width - 200),
    y: between(rect.y, area.y, area.y + area.height - 56),
    width, height,
  };
}

/** Moves one edge or corner. The opposite one stays where it is. */
export function resize(rect: Rect, edge: Edge, dx: number, dy: number, area: Rect): Rect {
  const next = { ...rect };
  const [right, bottom] = [rect.x + rect.width, rect.y + rect.height];
  if (edge.includes('e')) next.width = between(rect.width + dx, MIN.width, Math.max(area.x + area.width, right) - rect.x);
  if (edge.includes('s')) next.height = between(rect.height + dy, MIN.height, Math.max(area.y + area.height, bottom) - rect.y);
  if (edge.includes('w')) { next.x = between(rect.x + dx, Math.min(area.x, rect.x), right - MIN.width); next.width = right - next.x; }
  if (edge.includes('n')) { next.y = between(rect.y + dy, area.y, bottom - MIN.height); next.height = bottom - next.y; }
  return next;
}

export interface Card extends Rect { scale: number }
/** Places windows side by side, each scaled to fit, with `foot` pixels for a label under each. Every row is centred. */
export function spread(sizes: readonly Size[], area: Rect, foot = 44, gap = 24): Card[] {
  let best: Card[] = [];
  let most = 0;
  for (let cols = 1; cols <= sizes.length; cols++) {
    const rows = Math.ceil(sizes.length / cols);
    const width = Math.max(20, (area.width - gap * (cols - 1)) / cols);
    const height = Math.max(20, (area.height - gap * (rows - 1)) / rows - foot);
    const scales = sizes.map((s) => Math.min(0.72, width / s.width, height / s.height));
    const total = scales.reduce((a, b) => a + b, 0);
    if (total <= most) continue;
    most = total;
    // Side by side at their real widths, so narrow ones do not drift apart. A label needs at least `label` pixels.
    const label = Math.min(width, 120);
    const wide = sizes.map((s, i) => Math.max(label, s.width * scales[i]!));
    best = sizes.map((s, i) => {
      const row = Math.floor(i / cols);
      const scale = scales[i]!;
      const mates = wide.slice(row * cols, (row + 1) * cols);
      const left = area.x + (area.width - mates.reduce((a, b) => a + b, 0) - (mates.length - 1) * gap) / 2 + mates.slice(0, i % cols).reduce((a, b) => a + b + gap, 0);
      const top = area.y + row * (height + foot + gap);
      return { x: left + (wide[i]! - s.width * scale) / 2, y: top + (height - s.height * scale) / 2, width: s.width * scale, height: s.height * scale, scale };
    });
  }
  return best;
}
