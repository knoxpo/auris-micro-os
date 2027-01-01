import { CanvasTexture, LinearFilter, SRGBColorSpace, type Texture } from 'three';

/*
 * Draws the board, the package and the silicon of the processor on the home page.
 *
 * Each surface has a map of its paths. Red is where a path is, green is how far along it a point
 * is, and blue says how the path is used: above one half, signals run on it. The shader in
 * processor.ts moves light along green, so a signal can only ever follow a drawn path.
 *
 * Signals go both ways, so a second, smaller map has the order in which the paths appear when the
 * home page opens: red is how far a point is from the end nearer to the silicon, and green is
 * different for each path, so that they do not all come at once.
 */

export type Point = readonly [x: number, y: number];

/** The half sizes of the parts, in the units of the scene. */
export const BOARD = 13;
export const PACKAGE = 3.5;
export const DIE = 1.72;
/** Contacts on each side of the package. */
export const LEADS = 16;
export const LEAD_PITCH = 0.4;
/** Wires from each side of the die. */
export const WIRES = 20;
export const WIRE_PITCH = 0.158;
export const FLASH = { x: 6.9, z: 0, width: 2.3, depth: 3 };
export const CRYSTAL = { x: -1.4, z: -5.9, width: 1.9, depth: 1.1 };

/** A contact whose lane leaves the board, and goes on over the page. */
export interface Exit {
  side: 'left' | 'bottom';
  index: number;
}
const exits = (side: Exit['side'], ...indexes: number[]) => indexes.map((index): Exit => ({ side, index }));
/**
 * Which lanes leave the board. On the home page they go down. On the page of the Marketplace they go
 * to both sides, and the paths near them are short, so that none crosses a lane or the text.
 */
export const layouts = {
  down: { exits: exits('bottom', 0, 1, 2, 3), short: false },
  sides: { exits: [...exits('left', 0, 5, 10), ...exits('bottom', 15, 12, 7)], short: true },
};
export type Layout = keyof typeof layouts;

export const leadAt = (index: number) => (index - (LEADS - 1) / 2) * LEAD_PITCH;
export const wireAt = (index: number) => (index - (WIRES - 1) / 2) * WIRE_PITCH;

/** The same picture every time, without a stored one. */
function randomness(seed: number) {
  let state = seed;
  return () => {
    state = (state * 1664525 + 1013904223) >>> 0;
    return state / 2 ** 32;
  };
}

/** The paths of a surface, and the order in which they appear. */
export interface Drawing {
  paths: Texture;
  order: Texture;
}

/** How much smaller the map of the order is. */
const COARSE = 4;

class Sheet {
  private readonly order = document.createElement('canvas').getContext('2d') as CanvasRenderingContext2D;
  private count = 0;
  readonly canvas = document.createElement('canvas');
  readonly context: CanvasRenderingContext2D;
  constructor(
    readonly size: number,
    readonly half: number,
    background: string,
  ) {
    this.canvas.width = this.canvas.height = size;
    const context = this.canvas.getContext('2d');
    if (!context) throw new Error('No 2D canvas');
    this.context = context;
    context.fillStyle = background;
    context.fillRect(0, 0, size, size);
    context.lineCap = 'round';
    this.order.canvas.width = this.order.canvas.height = size / COARSE;
    // What belongs to no path comes last.
    this.order.fillStyle = 'rgb(255, 255, 0)';
    this.order.fillRect(0, 0, size / COARSE, size / COARSE);
    this.order.lineCap = 'round';
  }
  /** Returns what draws the pieces of one path into the map of the order. */
  ordered(width: number, outward: boolean) {
    const delay = Math.round(((this.count++ * 0.618034) % 1) * 255);
    this.order.lineWidth = Math.max(3, (this.long(width) * 2.2) / COARSE);
    return ([ax, ay]: Point, [bx, by]: Point, along: number) => {
      this.order.strokeStyle = `rgb(${Math.round((outward ? along : 1 - along) * 255)}, ${delay}, 0)`;
      this.order.beginPath();
      this.order.moveTo(this.at(ax) / COARSE, this.at(ay) / COARSE);
      this.order.lineTo(this.at(bx) / COARSE, this.at(by) / COARSE);
      this.order.stroke();
    };
  }
  drawing(anisotropy: number): Drawing {
    const order = new CanvasTexture(this.order.canvas);
    order.generateMipmaps = false;
    order.minFilter = LinearFilter;
    return { paths: this.texture(anisotropy, false), order };
  }
  at(value: number) {
    return ((value + this.half) / (2 * this.half)) * this.size;
  }
  long(value: number) {
    return (value / (2 * this.half)) * this.size;
  }
  box(x: number, y: number, width: number, height: number, colour: string) {
    this.context.fillStyle = colour;
    this.context.fillRect(this.at(x), this.at(y), this.long(width), this.long(height));
  }
  texture(anisotropy: number, colour: boolean): Texture {
    const texture = new CanvasTexture(this.canvas);
    texture.anisotropy = anisotropy;
    if (colour) texture.colorSpace = SRGBColorSpace;
    return texture;
  }
}

/** Draws one path. `use` is 0 to 1, and above 0.5 it carries signals. */
function path(sheet: Sheet, points: Point[], width: number, use: number) {
  const { context } = sheet;
  const lengths = points.slice(1).map((p, i) => Math.hypot(p[0] - points[i][0], p[1] - points[i][1]));
  const total = lengths.reduce((sum, length) => sum + length, 0);
  context.lineWidth = Math.max(1.4, sheet.long(width));
  const [start, end] = [points[0], points[points.length - 1]];
  const order = sheet.ordered(width, Math.hypot(...start) <= Math.hypot(...end));
  let before = 0;
  lengths.forEach((length, i) => {
    const pieces = Math.max(1, Math.ceil(sheet.long(length) / 6));
    for (let k = 0; k < pieces; k++) {
      const mix = (t: number): Point => [
        points[i][0] + (points[i + 1][0] - points[i][0]) * t,
        points[i][1] + (points[i + 1][1] - points[i][1]) * t,
      ];
      const [a, b] = [mix(k / pieces), mix((k + 1) / pieces)];
      const along = (before + (length * (k + 0.5)) / pieces) / total;
      context.strokeStyle = `rgb(255, ${Math.round(along * 255)}, ${Math.round(use * 255)})`;
      context.beginPath();
      context.moveTo(sheet.at(a[0]), sheet.at(a[1]));
      context.lineTo(sheet.at(b[0]), sheet.at(b[1]));
      context.stroke();
      order(a, b, along);
    }
    before += length;
  });
}

function via(sheet: Sheet, [x, y]: Point, radius: number) {
  const { context } = sheet;
  context.lineWidth = sheet.long(radius * 0.7);
  context.strokeStyle = 'rgb(255, 255, 0)';
  context.beginPath();
  context.arc(sheet.at(x), sheet.at(y), sheet.long(radius), 0, Math.PI * 2);
  context.stroke();
}

/** Cuts the corners of a path at 45 degrees, as on a real board. */
function cut(points: Point[], size: number): Point[] {
  return points.flatMap((point, i): Point[] => {
    const [last, next] = [points[i - 1], points[i + 1]];
    if (!last || !next) return [point];
    const towards = (other: Point): Point => {
      const length = Math.hypot(other[0] - point[0], other[1] - point[1]);
      const share = Math.min(size, length / 2) / (length || 1);
      return [point[0] + (other[0] - point[0]) * share, point[1] + (other[1] - point[1]) * share];
    };
    return [towards(last), towards(next)];
  });
}

/** The paths of the board: from the contacts of the package to the flash, the crystal and beyond. */
export function boardPaths(size: number, anisotropy: number, layout: Layout) {
  const { exits, short } = layouts[layout];
  const sheet = new Sheet(size, BOARD, '#000');
  const random = randomness(7);
  const width = 0.07;
  const edge = PACKAGE + 0.1;

  // Right: eight paths to the flash. Four go straight to it, and four around it.
  const near = FLASH.x - FLASH.width / 2 - 0.25;
  const far = FLASH.x + FLASH.width / 2 + 0.25;
  const pin = (i: number) => FLASH.z + (i - 1.5) * 0.7;
  for (let i = 0; i < 4; i++) {
    const from = leadAt(6 + i);
    const bend = 4.4 + (i < 2 ? i : 3 - i) * 0.2;
    path(sheet, cut([[edge, from], [bend, from], [bend, pin(i)], [near, pin(i)]], 0.3), width, 0.6 + i * 0.1);
  }
  for (let i = 0; i < 4; i++) {
    const up = i < 2 ? -1 : 1;
    const lane = i < 2 ? i : 3 - i;
    const from = leadAt(i < 2 ? 4 + i : 8 + i);
    const around = FLASH.z + up * (FLASH.depth / 2 + 0.75 - lane * 0.26);
    const back = far + 0.95 - lane * 0.26;
    path(
      sheet,
      cut([[edge, from], [4.0 + lane * 0.2, from], [4.0 + lane * 0.2, around], [back, around], [back, pin(i)], [far, pin(i)]], 0.34),
      width,
      i % 3 === 0 ? 0.85 : 0.3,
    );
  }
  // Top: two paths to the crystal.
  for (const [lead, side] of [[3, -1], [6, 1]] as const) {
    const from = leadAt(lead);
    const to = CRYSTAL.x + side * 0.62;
    path(sheet, cut([[to, CRYSTAL.z + 0.3], [to, -4.5], [from, -4.5], [from, -edge]], 0.35), width, 0.72);
  }
  // Everything else leaves in bundles, spreads and ends in a via.
  const leave = (side: 'top' | 'bottom' | 'left' | 'right', index: number) => {
    const from = leadAt(index);
    const spread = index - (LEADS - 1) / 2;
    const turn = 4.3 + Math.abs(spread) * 0.23;
    // Beside the lanes that leave the board, the others go straight, so that none crosses them.
    const straight = side === 'bottom' && spread < 0;
    const to = straight ? from : from + Math.sign(spread) * (0.6 + Math.abs(spread) * 0.24);
    const stub = short && (side === 'left' || side === 'bottom');
    const end = stub ? 4.1 + random() * 0.5 : 8.2 + random() * 4.4;
    const flat: Point[] = stub
      ? [[from, edge], [from, end]]
      : cut([[from, edge], [from, turn], [to, turn + Math.abs(to - from)], [to, end]], 0.16);
    const place = ([along, out]: Point): Point =>
      side === 'top' ? [along, -out] : side === 'bottom' ? [along, out] : side === 'left' ? [-out, along] : [out, along];
    const points = flat.map(place);
    const inward = random() < 0.5;
    path(sheet, inward ? points.toReversed() : points, width, random() < 0.42 ? 0.6 + random() * 0.4 : 0.2);
    via(sheet, place([stub ? from : to, end]), 0.11);
  };
  for (let i = 0; i < LEADS; i++) {
    for (const side of ['left', 'bottom'] as const)
      if (!exits.some((exit) => exit.side === side && exit.index === i)) leave(side, i);
    if (![2, 3, 4, 5, 6, 7].includes(i)) leave('top', i);
    if (i < 3 || i > 12) leave('right', i);
  }
  for (let i = 0; i < 90; i++) {
    const angle = random() * Math.PI * 2;
    const away = 5.2 + random() * 7;
    // Not under the lanes that leave the board.
    if (short ? Math.sin(angle) > -0.2 || Math.cos(angle) < -0.6 : angle > 1.7 && angle < 2.5) continue;
    via(sheet, [Math.cos(angle) * away, Math.sin(angle) * away], 0.06);
  }
  return sheet.drawing(anisotropy);
}

/** The paths inside the package: from the bond wires out to the contacts at its edge. */
export function packagePaths(size: number, anisotropy: number) {
  const sheet = new Sheet(size, PACKAGE, '#000');
  const random = randomness(3);
  for (let side = 0; side < 4; side++)
    for (let i = 0; i < WIRES; i++) {
      const from = wireAt(i);
      const to = leadAt(0) + ((LEADS - 1) * LEAD_PITCH * i) / (WIRES - 1);
      const start = DIE + 0.42;
      const turn = start + 0.12 + (1 - Math.abs(i - (WIRES - 1) / 2) / (WIRES / 2)) * 0.12;
      const flat: Point[] = [[from, start], [from, turn], [to, Math.min(turn + Math.abs(to - from), 3.2)], [to, PACKAGE]];
      const place = ([along, out]: Point): Point =>
        side === 0 ? [out, along] : side === 1 ? [along, out] : side === 2 ? [-out, along] : [along, -out];
      const points = flat.map(place);
      // The middle of the right side leads to the flash, so more happens there.
      const busy = random() < (side === 0 ? 0.6 : 0.35);
      path(sheet, side === 0 || random() < 0.5 ? points.toReversed() : points, 0.04, busy ? 0.55 + random() * 0.45 : 0.2);
    }
  return sheet.drawing(anisotropy);
}

interface Block {
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
  kind: 'logic' | 'memory' | 'analog';
  /** Auris does not use it yet, so nothing runs there. */
  quiet?: boolean;
}

/** The floorplan. An idea of the ESP32 with the parts that Auris works with, not its real layout. */
const blocks: Block[] = [
  { name: 'core 0', x: -1.5, y: -1.5, width: 1.42, height: 1.2, kind: 'logic' },
  { name: 'core 1', x: 0.08, y: -1.5, width: 1.42, height: 1.2, kind: 'logic', quiet: true },
  { name: 'ram', x: -1.5, y: 0.3, width: 1.72, height: 0.72, kind: 'memory' },
  { name: 'rom', x: 0.38, y: 0.3, width: 0.5, height: 0.72, kind: 'memory' },
  { name: 'radio', x: 1.0, y: 0.3, width: 0.5, height: 1.2, kind: 'analog', quiet: true },
  { name: 'timers', x: -1.5, y: 1.16, width: 0.52, height: 0.34, kind: 'logic' },
  { name: 'interrupts', x: -0.88, y: 1.16, width: 0.52, height: 0.34, kind: 'logic' },
  { name: 'serial', x: -0.26, y: 1.16, width: 0.52, height: 0.34, kind: 'logic' },
  { name: 'rtc memory', x: 0.36, y: 1.16, width: 0.52, height: 0.34, kind: 'memory' },
];

/** The silicon: blocks full of cells, in greys that the light then colours. */
export function dieSurface(size: number, anisotropy: number) {
  const sheet = new Sheet(size, DIE, '#1a1a22');
  const random = randomness(11);
  const grey = (light: number, blue = 1.16) => {
    const value = Math.round(light * 255);
    return `rgb(${value}, ${Math.round(value * 1.01)}, ${Math.min(255, Math.round(value * blue))})`;
  };
  for (const { x, y, width, height, kind, quiet } of blocks) {
    const base = quiet ? 0.15 : 0.23;
    sheet.box(x - 0.025, y - 0.025, width + 0.05, height + 0.05, grey(base * 0.55));
    sheet.box(x, y, width, height, grey(base));
    if (kind === 'memory') {
      // Banks of cells, with a strip of amplifiers between them.
      const columns = Math.max(2, Math.round(width / 0.42));
      const rows = height > 0.5 ? 2 : 1;
      const [w, h] = [width / columns, height / rows];
      for (let c = 0; c < columns; c++)
        for (let r = 0; r < rows; r++) {
          const [left, top] = [x + c * w + 0.02, y + r * h + 0.02];
          sheet.box(left, top, w - 0.04, h - 0.04, grey(base + 0.16));
          for (let line = 0; line < (h - 0.04) / 0.016; line++)
            sheet.box(left, top + line * 0.016, w - 0.04, 0.006, grey(base + 0.02 + (line % 8 === 0 ? -0.08 : 0)));
          sheet.box(left + (w - 0.04) / 2 - 0.008, top, 0.016, h - 0.04, grey(base - 0.06));
        }
    } else if (kind === 'analog') {
      // Coils and capacitors.
      const { context } = sheet;
      for (let i = 0; i < 3; i++)
        for (let ring = 0; ring < 5; ring++) {
          context.strokeStyle = grey(base + 0.15);
          context.lineWidth = sheet.long(0.012);
          context.beginPath();
          context.arc(sheet.at(x + width / 2), sheet.at(y + 0.22 + i * 0.38), sheet.long(0.05 + ring * 0.025), 0.5, 6);
          context.stroke();
        }
    } else {
      // Units of standard cells, and small memories at one side.
      for (let i = 0; i < 26 * width * height + 4; i++) {
        const [w, h] = [0.08 + random() * 0.3, 0.06 + random() * 0.22];
        const [left, top] = [x + random() * Math.max(0, width - w), y + random() * Math.max(0, height - h)];
        const [wide, high] = [Math.min(w, width), Math.min(h, height)];
        sheet.box(left, top, wide, high, grey(base + (random() - 0.4) * 0.12));
      }
      for (let i = 0; i < 5200 * width * height; i++)
        sheet.box(
          x + random() * (width - 0.03),
          y + random() * (height - 0.01),
          0.006 + random() * 0.024,
          0.007,
          grey(base + (random() - 0.35) * 0.24),
        );
      if (width > 1)
        for (let i = 0; i < 4; i++) {
          sheet.box(x + 0.06 + i * 0.33, y + 0.06, 0.28, 0.2, grey(base + 0.15));
          for (let line = 0; line < 12; line++)
            sheet.box(x + 0.06 + i * 0.33, y + 0.06 + line * 0.017, 0.28, 0.005, grey(base));
        }
    }
  }
  for (let side = 0; side < 4; side++)
    for (let i = 0; i < WIRES; i++) {
      const along = wireAt(i) - 0.045;
      const out = DIE - 0.13;
      const [px, py] = side === 0 ? [out, along] : side === 1 ? [along, out] : side === 2 ? [-out - 0.09, along] : [along, -out - 0.09];
      sheet.box(px, py, 0.09, 0.09, '#b99a62');
    }
  return sheet.texture(anisotropy, true);
}

/** The bus between the blocks. Every signal on the silicon goes over it. */
export function diePaths(size: number, anisotropy: number) {
  const sheet = new Sheet(size, DIE, '#000');
  const lane = 0.026;
  const width = 0.011;
  // Lanes that run the whole length of the bus, idle.
  for (let i = 0; i < 9; i++) path(sheet, [[-1.5, -0.11 + i * lane], [1.5, -0.11 + i * lane]], width, 0.2);

  /** From a port of one block along one lane of the bus to a port of another. */
  const link = (from: Point, to: Point, first: number, lanes: number, use: number) => {
    for (let i = 0; i < lanes; i++) {
      const y = -0.11 + (first + i) * lane;
      const side = i * lane;
      const turn = from[0] < to[0] === from[1] < y ? -side : side;
      const end = from[0] < to[0] === to[1] < y ? side : -side;
      path(
        sheet,
        cut([[from[0] + turn, from[1]], [from[0] + turn, y], [to[0] + end, y], [to[0] + end, to[1]]], 0.03),
        width,
        use + i * 0.05,
      );
    }
  };
  const row = 1.16;
  link([0.8, -0.3], [0.62, 0.3], 0, 2, 0.2); // core 1, not used
  link([1.25, 0.3], [0.95, -0.3], 1, 2, 0.2); // radio, not used
  link([-1.3, 0.3], [-0.5, -0.3], 0, 3, 0.75); // memory to core 0
  link([-1.0, -0.3], [-0.2, 0.3], 4, 3, 0.62); // core 0 to memory
  link([0.55, 0.3], [-0.35, -0.3], 7, 2, 0.88); // ROM to core 0
  // The small blocks come up through the channel beside the memory.
  for (const [i, x] of [-1.24, -0.62, 0, 0.62].entries()) {
    const channel = 0.27 + i * 0.022;
    const y = 1.055 + i * 0.022;
    path(
      sheet,
      cut([[x, row], [x, y], [channel, y], [channel, -0.11 + (3 + i) * lane], [-0.75 - i * 0.05, -0.11 + (3 + i) * lane], [-0.75 - i * 0.05, -0.3]], 0.03),
      width,
      i === 3 ? 0.3 : 0.6 + i * 0.12,
    );
  }
  // From the flash, through the pads at the right edge.
  for (let i = 0; i < 4; i++) {
    const y = -0.11 + (2 + i) * lane;
    path(sheet, cut([[DIE - 0.09, wireAt(8 + i)], [1.56 + i * 0.012, wireAt(8 + i)], [1.56 + i * 0.012, y], [-0.95 + i * lane, y], [-0.95 + i * lane, 0.3]], 0.03), width, 0.7 + i * 0.07);
  }
  return sheet.drawing(anisotropy);
}
