/*
 * Priority inheritance, as in `crates/kernel/src/sched.rs`, on three threads and one mutex. `log`
 * holds the mutex, `pump` needs it, and `sensor` has work of its own. One step is one column of the
 * drawing. The times are made up.
 */
export const threads = [
  { name: 'pump', priority: 20 },
  { name: 'sensor', priority: 10 },
  { name: 'log', priority: 5 },
] as const;
type Name = (typeof threads)[number]['name'];

export const columns = 48;
/** When the pump wants the mutex, and when the sensor has something to do. */
export const wants = 4;
const wakes = 6;

export interface Run {
  /** Who ran in each step. */
  ran: Name[];
  /** Who held the mutex in each step. */
  held: Array<Name | undefined>;
  /** For how many steps the pump waited, from `wants` on. */
  waited: number;
}

export function play(inherits: boolean, sensorWork: number): Run {
  const left = { pump: 5, sensor: sensorWork, log: 10 };
  const result: Run = { ran: [], held: [], waited: 0 };
  let holder: Name | undefined = 'log';
  for (let time = 0; time < columns; time++) {
    const pump = time >= wants && left.pump > 0;
    const waits: boolean = pump && holder === 'log';
    if (pump && !waits) holder = 'pump';
    const sensor = time >= wakes && left.sensor > 0;
    // While the pump waits, log runs at the priority of the pump, which is above the sensor.
    const runs: Name = pump && !waits ? 'pump' : sensor && !(waits && inherits) ? 'sensor' : 'log';
    result.ran.push(runs);
    result.held.push(holder);
    if (waits) result.waited++;
    if (left[runs] > 0) left[runs]--;
    if (holder && runs === holder && left[runs] === 0) holder = undefined;
  }
  return result;
}
