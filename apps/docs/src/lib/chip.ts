/*
 * How the chip on the home page comes apart into its layers. Everything follows from one number:
 * 0 is the closed chip, and 1 is the open one. The uppermost layer stays where it is.
 */

/** The distance from one layer to the next, open and closed. */
export const GAP = 62;
export const CLOSED = 6;

/** How long the last layer waits, as a share of the way of one layer. */
const WAIT = 0.6;

const between = (value: number) => Math.min(1, Math.max(0, value));
const ease = (t: number) => (t < 0.5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2);

/** How far each layer has come, from 0 to 1. The lowest goes first, so none passes another. */
export const progress = (open: number, count: number) =>
  Array.from({ length: count }, (_, level) =>
    ease(between(open * (1 + WAIT) - (WAIT * (count - 1 - level)) / (count - 1))),
  );

/** How far each layer is from its place in the open chip. Below 0 is above that place. */
export const offsets = (open: number, count: number) =>
  progress(open, count).map((share, level) => (share - 1) * level * (GAP - CLOSED));

/** Stretches a bridge that goes from `from` to `to`, when its two ends have moved. */
export function stretch(from: number, to: number, above: number, below: number) {
  const scale = Math.max(0, (to + below - from - above) / (to - from));
  return `matrix(1 0 0 ${scale} 0 ${from + above - scale * from})`;
}
