/*
 * How the home page opens: the glyph of Auris draws itself in the middle of the empty window, and
 * becomes the rim and the silicon of a processor, see intro-mark.ts. The processor then builds
 * itself there, seen from straight above. Light draws the rim of its package, and the threads inside grow from there to the
 * silicon. The silicon wakes, and the paths of the board grow out of the pins to the memory and the
 * other parts. Then it tilts, moves to its place, and the lanes, the text and the header arrive.
 *
 * It plays once for each load of the site, and not with reduced motion. The page is at its top and
 * does not scroll until the processor is in its place. A click or a key makes it hurry. If the
 * picture is late or fails, the page comes without it.
 */

/** Seconds that belong to the glyph, before the processor begins. */
export const LEAD = 1.6;
/** Seconds from the first light to the moment when the text arrives, and to the end. */
export const ARRIVE = LEAD + 3.05;
export const END = LEAD + 3.6;

/** The parts in the order in which they come. Each is 0 before and 1 when it is there. */
export const parts = ['rim', 'threads', 'body', 'wires', 'die', 'pins', 'lines', 'parts', 'board'] as const;
export type Part = (typeof parts)[number];

/** When each of them begins to come, and when it is there, in seconds after the glyph. */
const times: Record<Part, [from: number, to: number]> = {
  rim: [0.1, 0.85],
  threads: [0.65, 1.3],
  body: [0.8, 1.5],
  wires: [1.15, 1.4],
  die: [1.2, 1.6],
  pins: [1.35, 1.75],
  lines: [1.5, 2.5],
  parts: [1.75, 2.45],
  board: [1.7, 2.6],
};

export interface Moment extends Record<Part, number> {
  /** How much brighter than usual the paths are. */
  surge: number;
  /** The glow around the package while the silicon wakes. */
  core: number;
  /** 0 in the middle of the window, 1 in its place. */
  move: number;
}

const part = (time: number, from: number, to: number) => Math.min(1, Math.max(0, (time - from) / (to - from)));
const soft = (x: number) => x * x * (3 - 2 * x);
const swing = (x: number) => (x < 0.5 ? 4 * x ** 3 : 1 - (2 - 2 * x) ** 3 / 2);

/** The picture as it is without an opening, and after it. */
const all = (value: (part: Part) => number) =>
  Object.fromEntries(parts.map((each) => [each, value(each)])) as Record<Part, number>;
export const rest: Moment = { ...all(() => 1), surge: 1, core: 0, move: 1 };

export function momentAt(seconds: number): Moment {
  if (seconds >= END) return rest;
  const time = seconds - LEAD;
  const end = END - LEAD;
  return {
    ...all((each) => soft(part(time, ...times[each]))),
    // The silicon wakes with a burst, which goes out over the paths.
    surge: 1 + 1.8 * soft(part(time, 1.2, 1.6)) * (1 - soft(part(time, 2.3, end))),
    core: soft(part(time, 1.15, 1.6)) * (1 - soft(part(time, 1.7, 2.8))) * 0.75,
    move: swing(part(time, 2.1, end)),
  };
}

type State = 'wait' | 'arrive' | undefined;
/** Longer than any of the animations in styles/home.css that bring the page. */
const SETTLED = 1800;
/** The page does not wait longer than this for the picture, or for the end of the opening. */
const LATE = 2500;
const STUCK = 9500;

let state: State;
let played = false;
let timer: ReturnType<typeof setTimeout> | undefined;
let hurry: (() => void) | undefined;
const listeners = new Set<() => void>();

/** The reader went back to a page of this visit, and wants to be where they were. */
let returned = false;
if (typeof window !== 'undefined')
  addEventListener('popstate', () => {
    returned = true;
  });

function become(next: State) {
  state = next;
  if (next) document.documentElement.dataset.intro = next;
  else delete document.documentElement.dataset.intro;
  for (const listener of listeners) listener();
}

const onClick = () => (hurry ? hurry() : arrive());
const onKey = ({ key, metaKey, ctrlKey, altKey, repeat }: KeyboardEvent) => {
  // Not the keys that loaded the page again.
  if (!metaKey && !ctrlKey && !altKey && !repeat && !['Meta', 'Control', 'Alt', 'Shift', 'F5'].includes(key)) onClick();
};
/** After a reload, the browser and the router go to where the reader was. Not during the opening. */
const toTop = () => {
  if (scrollY !== 0) scrollTo({ top: 0, behavior: 'instant' });
};

/** Lets the page scroll again. */
export function release() {
  removeEventListener('scroll', toTop);
  delete document.documentElement.dataset.held;
}

function stop() {
  clearTimeout(timer);
  hurry = undefined;
  removeEventListener('click', onClick);
  removeEventListener('keydown', onKey);
}

/** Lets the page come. */
export function arrive(late = false) {
  if (state !== 'wait') return;
  // If the time ran out, the picture catches up.
  if (late) hurry?.();
  const picture = hurry;
  stop();
  played = true;
  become('arrive');
  if (late || !picture) release();
  timer = setTimeout(() => {
    release();
    become(undefined);
  }, SETTLED);
}

/** Holds the page back, before it is drawn for the first time. Returns what gives it free. */
export function open() {
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  // Who opens a section, or goes back, wants to be there.
  if (played || still || returned || location.hash) {
    played = true;
    return () => {};
  }
  become('wait');
  timer = setTimeout(arrive, LATE, true);
  addEventListener('click', onClick);
  addEventListener('keydown', onKey);
  document.documentElement.dataset.held = '';
  toTop();
  addEventListener('scroll', toTop, { passive: true });
  return () => {
    stop();
    release();
    become(undefined);
  };
}

/** The picture is ready to play the opening. Returns false if the page did not wait for it. */
export function begin(faster: () => void) {
  if (state !== 'wait') return false;
  hurry = faster;
  clearTimeout(timer);
  timer = setTimeout(arrive, STUCK, true);
  return true;
}

export const waiting = () => state === 'wait';

export function onIntro(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}
