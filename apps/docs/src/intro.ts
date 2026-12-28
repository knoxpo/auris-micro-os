/*
 * How the home page opens: the processor wakes in the middle of the window, seen from straight
 * above. Light goes out from the silicon to the board. Then it tilts, moves to its place, and the
 * lanes, the text and the header arrive.
 *
 * It plays once for each load of the site, and not with reduced motion. Any key, press or scroll
 * makes it hurry. If the picture is late or fails, the page comes without it.
 */

/** Seconds from the first light to the moment when the text arrives, and to the end. */
export const ARRIVE = 2.55;
export const END = 3.1;

export interface Moment {
  /** How far from the middle of the silicon the parts are there, in the units of the scene. */
  wake: number;
  /** The light at the edge of that. */
  rim: number;
  /** How much brighter than usual the paths are. */
  surge: number;
  /** The glow behind the silicon before it is there. */
  core: number;
  /** 0 in the middle of the window, 1 in its place. */
  move: number;
}

const part = (time: number, from: number, to: number) => Math.min(1, Math.max(0, (time - from) / (to - from)));
const soft = (x: number) => x * x * (3 - 2 * x);
const swing = (x: number) => (x < 0.5 ? 4 * x ** 3 : 1 - (2 - 2 * x) ** 3 / 2);

/** The picture as it is without an opening, and after it. */
export const rest: Moment = { wake: 99, rim: 0, surge: 1, core: 0, move: 1 };

export function momentAt(time: number): Moment {
  if (time >= END) return rest;
  return {
    // The silicon, then its package, then the board.
    wake: 2.5 * soft(part(time, 0.15, 0.75)) + 3 * soft(part(time, 0.85, 1.35)) + 8 * soft(part(time, 1.35, 2.2)),
    rim: part(time, 0.1, 0.3) * (1 - part(time, 1.7, 2.2)),
    surge: 1 + 1.6 * soft(part(time, 0.3, 0.8)) * (1 - soft(part(time, 1.9, END))),
    core: soft(part(time, 0, 0.45)) * (1 - soft(part(time, 1.2, 2.4))),
    move: swing(part(time, 1.6, END)),
  };
}

type State = 'wait' | 'arrive' | undefined;
/** Longer than any of the animations in style.css that bring the page. */
const SETTLED = 1800;
/** The page does not wait longer than this for the picture, or for the end of the opening. */
const LATE = 2500;
const STUCK = 7000;

let state: State;
let played = false;
let timer: ReturnType<typeof setTimeout> | undefined;
let hurry: (() => void) | undefined;
const listeners = new Set<() => void>();
const signs = ['pointerdown', 'keydown', 'wheel', 'touchmove'] as const;

function become(next: State) {
  state = next;
  if (next) document.documentElement.dataset.intro = next;
  else delete document.documentElement.dataset.intro;
  for (const listener of listeners) listener();
}

const onSign = () => (hurry ? hurry() : arrive());
/** The browser went back to where the reader was. There the picture is not on the screen. */
const onScroll = () => {
  if (scrollY > innerHeight / 2) arrive(true);
};

function stop() {
  clearTimeout(timer);
  hurry = undefined;
  for (const sign of signs) removeEventListener(sign, onSign);
  removeEventListener('scroll', onScroll);
}

/** Lets the page come. */
export function arrive(late = false) {
  if (state !== 'wait') return;
  // If the time ran out, the picture catches up.
  if (late) hurry?.();
  stop();
  played = true;
  become('arrive');
  timer = setTimeout(() => become(undefined), SETTLED);
}

/** Holds the page back, before it is drawn for the first time. Returns what gives it free. */
export function open() {
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  // A reader who comes back to a place further down, or to a section, wants to be there.
  if (played || still || scrollY > 0 || location.hash) {
    played = true;
    return () => {};
  }
  become('wait');
  timer = setTimeout(arrive, LATE, true);
  for (const sign of signs) addEventListener(sign, onSign, { passive: true });
  addEventListener('scroll', onScroll, { passive: true });
  return () => {
    stop();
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
