/* The rules behind the pictures of the reference pages. */

/** Calls inside a thread, and the bytes of stack that each one takes. The numbers are made up. */
export const calls = [
  { name: 'hello', bytes: 240 },
  { name: 'println!', bytes: 368 },
  { name: 'write the number', bytes: 288 },
  { name: 'a very deep call', bytes: 224 },
] as const;
/** What the kernel checks at the bottom of each stack. */
export const guard = 32;
export const usedBy = (depth: number) =>
  calls.slice(0, depth).reduce((sum, { bytes }) => sum + bytes, 0);
export const overrun = (used: number, size: number) => used > size - guard;

/** When each round of work begins, in milliseconds. */
export const rounds = (work: number, until: boolean, period = 100, count = 5) =>
  Array.from({ length: count }, (_, i) => i * (until ? Math.max(period, work) : period + work));

export interface ButtonNews {
  at: number;
  name: 'Pressed' | 'LongPressed' | 'Released';
}
/** The rule of `drivers/gpio-button`: a level counts once it has been steady for `debounce`. The
 * numbers are those of a board file that names none. */
export function buttonEvents(held: number, debounce = 50, long = 1000): ButtonNews[] {
  if (held < debounce) return [];
  return [
    { at: debounce, name: 'Pressed' },
    ...(held >= long ? [{ at: long, name: 'LongPressed' } as const] : []),
    { at: held + debounce, name: 'Released' },
  ];
}
