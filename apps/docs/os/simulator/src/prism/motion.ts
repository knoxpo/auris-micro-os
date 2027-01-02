import { type RefObject, useLayoutEffect, useRef } from 'react';
import { flushSync } from 'react-dom';

/** How far a spring has come at `t`, from 0 to 1. It passes its goal by a twentieth and settles. */
export const settle = (t: number) => (t >= 1 ? 1 : 1 - Math.exp(-6.5 * t) * (Math.cos(7 * t) + (6.5 / 7) * Math.sin(7 * t)));

/** Arrivals slow down, departures speed up, and things that stay on screen do both. Only glass that is touched springs. */
export const ease = { in: 'cubic-bezier(.16, 1, .3, 1)', out: 'cubic-bezier(.4, 0, 1, 1)', move: 'cubic-bezier(.3, 0, .1, 1)', spring: `linear(${Array.from({ length: 21 }, (_, i) => settle(i / 20).toFixed(3)).join()})` } as const;

/** False with reduced motion and with power saving. The theme decides; see tokens.ts. */
export const moves = (el: Element) => getComputedStyle(el).getPropertyValue('--p-motion').trim() !== '0';

/** Plays keyframes once, or does nothing when motion is off. */
export const play = (el: Element, frames: Keyframe[], duration: number, easing: string = ease.in) =>
  moves(el) ? el.animate(frames, { duration, easing }) : null;

/** Animates something React is about to remove: an inert copy plays the exit, so app code never waits for it. */
export function leave(el: HTMLElement, frames: Keyframe[], duration: number, easing: string = ease.out) {
  if (!el.isConnected || !moves(el)) return;
  const ghost = el.cloneNode(true) as HTMLElement;
  ghost.inert = true;
  ghost.setAttribute('aria-hidden', 'true');
  ghost.dataset.ghost = '';
  delete ghost.dataset.focused;
  el.after(ghost);
  // A copy starts unscrolled, which would show as a jump.
  const copies = ghost.getElementsByTagName('*');
  [...el.getElementsByTagName('*')].forEach((from, i) => { if (from.scrollTop) copies[i]!.scrollTop = from.scrollTop; });
  const end = () => ghost.remove();
  ghost.animate(frames, { duration, easing, fill: 'forwards' }).finished.then(end, end);
}

/** Exit animation for the element in `ref` when its component unmounts. */
export function useLeave(ref: RefObject<HTMLElement | null>, frames: Keyframe[], duration = 120) {
  useLayoutEffect(() => {
    const el = ref.current;
    return () => { if (el) leave(el, frames, duration); };
  }, []);
}

/** New content slides in from the side it was entered from. `key` names the content, `depth` how deep it is. */
export function useTravel(ref: RefObject<HTMLElement | null>, key: string, depth: number) {
  const was = useRef({ key, depth });
  useLayoutEffect(() => {
    const from = was.current;
    was.current = { key, depth };
    if (from.key === key || !ref.current) return;
    const side = Math.sign(depth - from.depth);
    play(ref.current, [{ opacity: 0, translate: side ? `${side * 22}px 0` : '0 8px' }, { opacity: 1, translate: '0 0' }], 220);
  }, [key, depth]);
}

/** The new look fades in. Not a view transition: those swallow every press until they end. */
export function fade(change: () => void) {
  flushSync(change);
  const stage = document.querySelector('.stage');
  if (stage) play(stage, [{ opacity: 0.4 }, { opacity: 1 }], 220, 'ease-out');
}
