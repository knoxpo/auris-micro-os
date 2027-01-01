import { LEAD } from './intro';
import { drawing } from '@/components/logo';

/*
 * The first seconds of the opening, before the processor: light draws the glyph of Auris with all
 * four corners, the top right one breaks off, flies into the window of the glyph and becomes its
 * core. That is the exact mark, and it blinks. Then the shell becomes the metal rim of the package
 * and the core the silicon, and intro.ts goes on from there.
 *
 * Every shape is a list of numbers for the same commands, so any two of them can be mixed.
 */

type Shape = { commands: string; numbers: number[] };

/** A path of the brand, with its H and V written as L. */
function shape(path: string): Shape {
  const numbers: number[] = [];
  let commands = '';
  for (const [, command, rest] of path.matchAll(/([MLHVCZ])([^MLHVCZ]*)/g)) {
    const own = rest.trim() ? rest.trim().split(/\s+/).map(Number) : [];
    if (command === 'H') own.push(numbers[numbers.length - 1]);
    if (command === 'V') own.unshift(numbers[numbers.length - 2]);
    commands += command === 'H' || command === 'V' ? 'L' : command;
    numbers.push(...own);
  }
  return { commands, numbers };
}
const size: Record<string, number> = { M: 2, L: 2, C: 6, Z: 0 };
function write(commands: string, numbers: number[]) {
  let at = 0;
  return [...commands]
    .map((command) => [command, ...numbers.slice(at, (at += size[command])).map((x) => +x.toFixed(2))].join(' '))
    .join(' ');
}
const mix = (from: number[], to: number[], by: number) => from.map((x, i) => x + (to[i] - x) * by);

const [outer, hole] = drawing.shell.split(/(?<=Z)\s*/).map(shape);
const core = shape(drawing.core);

/** The middle of the glyph, and of the package. */
export const MIDDLE = [50, 53] as const;
/** Half the width of the glyph, which becomes half the width of the rim. */
export const HALF = 50;
const [X, Y] = MIDDLE;

/** The glyph before its corner breaks off. The notch and `corner` share their edge. */
const whole = [...outer.numbers];
whole.splice(4, 6, 90, 0, 100, 8, 100, 18);
const corner = [
  77, 0, 77, 0, 90, 0, 100, 8, 100, 18, 100, 18, 100, 18, 100, 18, 100, 18,
  94, 18, 84, 18, 75, 11, 77, 0, 77, 0, 77, 0, 77, 0, 77, 0,
];

/** A square around the middle, with the commands of the core. */
function square(half: number, radius: number) {
  const [l, r, t, b, bend] = [X - half, X + half, Y - half, Y + half, radius * 0.448];
  return [
    l + radius, t, r - radius, t, r - bend, t, r, t + bend, r, t + radius,
    r, b - radius, r, b - bend, r - bend, b, r - radius, b,
    l + radius, b, l + bend, b, l, b - bend, l, b - radius,
    l, t + radius, l, t + bend, l + bend, t, l + radius, t,
  ];
}
/** The rim and the silicon of processor.ts, at this scale. */
const rim = square(HALF, 5.8);
rim.splice(10, 0, ...rim.slice(8, 10));
const silicon = square(25.5, 0.5);
/** The hole goes round the other way. */
const inside = square(44, 3.1);
const opening: number[] = [];
for (let i = inside.length - 2; i >= 0; i -= 2) opening.push(inside[i], inside[i + 1]);

const part = (time: number, from: number, to: number) => Math.min(1, Math.max(0, (time - from) / (to - from)));
const soft = (x: number) => x * x * (3 - 2 * x);

const BREAK = 0.6;
/** From here to `CHANGE`, it is the exact mark, except while it blinks. */
export const LANDED = 1.02;
export const CHANGE = 1.22;

export interface Mark {
  /** The outline that light draws, how much of it is there, and how bright it is. */
  outer: string;
  hole: string;
  drawn: number;
  line: number;
  /** How solid the shell and the core are. */
  shell: number;
  core: string;
  eye: number;
}

/** The mark at a second of the opening. Undefined once the processor has taken its place. */
export function markAt(time: number): Mark | undefined {
  if (time >= LEAD + 1.6) return;
  const change = soft(part(time, CHANGE, LEAD));
  // The corner first jumps away from the glyph, and then dives into it.
  const away = soft(part(time, BREAK, 0.76)) * (1 - soft(part(time, 0.74, 0.95)));
  const flown = mix(corner, core.numbers, soft(part(time, 0.74, LANDED)));
  const blink = 1 - 0.88 * Math.sin(Math.PI * part(time, 1.06, 1.2));
  const eye = mix(flown, silicon, change).map((value, i) =>
    i % 2 ? 66.5 + (value - 14 * away - 66.5) * blink : value + 15 * away,
  );
  return {
    outer: write(outer.commands, mix(time < BREAK ? whole : outer.numbers, rim, change)),
    hole: write(hole.commands, mix(hole.numbers, opening, change)),
    drawn: soft(part(time, 0, 0.42)),
    line: 1 - part(time, 0.42, 0.56),
    // The real rim is drawn over the shell, and the real silicon wakes behind the core.
    shell: soft(part(time, 0.32, 0.53)) * (1 - soft(part(time, LEAD + 0.5, LEAD + 0.95))),
    core: write(core.commands, eye),
    eye: time < BREAK ? 0 : 1 - soft(part(time, LEAD + 1.2, LEAD + 1.6)),
  };
}
