/*
 * The rule of `crates/kernel/src/sched.rs`, on three threads: of those that have something to do,
 * the one with the highest priority runs. One step is one column of the drawing.
 */
export const threads = [
  { name: 'pump', priority: 20 },
  { name: 'sensor', priority: 10 },
  { name: 'log', priority: 5 },
] as const;
export type ThreadName = (typeof threads)[number]['name'];

export interface Schedule {
  /** Steps of work that a thread still has. `log` always has some. */
  work: Record<'pump' | 'sensor', number>;
  /** Who ran in each step, newest last. */
  past: ThreadName[];
  /** The steps in which somebody pressed the stop button. */
  pressed: number[];
  time: number;
}

export const columns = 96;

export const running = ({ work }: Schedule): ThreadName =>
  work.pump > 0 ? 'pump' : work.sensor > 0 ? 'sensor' : 'log';

export function step(now: Schedule): Schedule {
  const work = { ...now.work };
  // The sensor has a new value every 32 steps.
  if (now.time % 32 === 0) work.sensor += 9;
  const runs = running({ ...now, work });
  if (runs !== 'log') work[runs] -= 1;
  return {
    work,
    past: [...now.past, runs].slice(-columns),
    pressed: now.pressed.filter((time) => time > now.time - columns),
    time: now.time + 1,
  };
}

export const press = (now: Schedule): Schedule => ({
  ...now,
  work: { ...now.work, pump: 7 },
  pressed: [...now.pressed, now.time],
});

export function after(now: Schedule, steps: number): Schedule {
  let next = now;
  for (let i = 0; i < steps; i++) next = step(next);
  return next;
}

export const begin = () =>
  after(press(after({ work: { pump: 0, sensor: 0 }, past: [], pressed: [], time: 0 }, 37)), 59);
