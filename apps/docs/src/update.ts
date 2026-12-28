import { phase4 } from './status';

/*
 * The steps of an update, and what starts after a power cut in each of them, as in the table of
 * content/docs/ota/trial.md and in `choose` of crates/boot/src/lib.rs.
 */
export const phases = [
  { name: 'Version 2 is being written', short: 'Write', from: 0, slotB: '', text: 'Version 1 goes on running. The record of version 2 is written last.' },
  { name: 'Slot B is being selected', short: 'Select', from: 50, slotB: 'complete', text: 'A small record says that slot B is next. The record of version 1 stays.' },
  { name: 'Version 2 is on trial', short: 'Trial', from: 64, slotB: 'on trial', text: 'It has five seconds to show that it works. The trial is already used up.' },
  { name: 'Version 2 is confirmed', short: 'Confirmed', from: 84, slotB: 'confirmed', text: 'From now on, this is the version to go back to.' },
] as const;

/** Where the record that selects slot B is complete. */
const selected = 60;

export const phaseAt = (at: number) => phases.findLast((phase) => at >= phase.from) ?? phases[0];

export function afterCut(at: number): { slot: 'A' | 'B'; text: string } {
  if (at < phases[1].from)
    return { slot: 'A', text: 'Version 1 starts. The record of version 2 was not there yet, so slot B does not count.' };
  if (at < selected)
    return { slot: 'A', text: 'Version 1 starts. The selection was not complete, so it does not count.' };
  if (at < phases[2].from)
    return { slot: 'B', text: 'Version 2 starts its trial. The selection was just complete.' };
  if (at < phases[3].from)
    return { slot: 'A', text: 'Version 1 is back. Version 2 had one trial and did not confirm in time.' };
  return { slot: 'B', text: 'Version 2 starts. It has confirmed itself.' };
}

/** The way of an update from the source to a confirmed version. */
export const path = [
  { name: 'Build', state: 'Works', text: 'auris build makes the image, with its version, its target and a SHA-256 over every byte.' },
  { name: 'Sign', state: phase4, text: 'A signature shows that the update comes from you. A device refuses one that was signed with another key. It passed on the board, and comes next.' },
  { name: 'Send', state: 'Cable only', text: 'The image goes to the device by cable. Tested, and next: the program goes on running meanwhile, and a broken transfer goes on where it stopped. By radio is still to come.' },
  { name: 'Check', state: 'Works', text: 'Before each start, the bootloader checks the record, the target and every byte.' },
  { name: 'Try', state: 'Works', text: 'The new version gets a single start. The bootloader notes that before it jumps to it.' },
  { name: 'Confirm', state: 'Works', text: 'After five seconds, the program confirms itself. Otherwise the old one comes back at the next start.' },
];

/** What a new version may do in its trial, as in content/docs/ota/trial.md. */
export const outcomes: Array<{ name: string; text: string; steps: string[]; runs: 1 | 2; note?: string }> = [
  {
    name: 'It works',
    text: 'It runs for five seconds',
    steps: ['The bootloader starts version 2 and notes that the trial is used', 'Five seconds go by', 'Version 2 confirms itself'],
    runs: 2,
    note: 'From now on, it is the version to go back to.',
  },
  {
    name: 'It crashes',
    text: 'It panics at the start',
    steps: ['The bootloader starts version 2 and notes that the trial is used', 'Version 2 panics, leaves a crash record, and the chip resets', 'The bootloader sees a trial without a confirmation, and refuses version 2'],
    runs: 1,
  },
  {
    name: 'It hangs',
    text: 'The whole system stands still',
    steps: ['The bootloader starts version 2 and notes that the trial is used', 'Nothing moves any more, and the watchdog resets the chip', 'The bootloader sees a trial without a confirmation, and refuses version 2'],
    runs: 1,
  },
  {
    name: 'It is damaged',
    text: 'One bit is wrong',
    steps: ['The bootloader reads version 2 and works out its SHA-256', 'It does not match, so version 2 is never started'],
    runs: 1,
  },
  {
    name: 'One thread is stuck',
    text: 'The others go on',
    steps: ['The bootloader starts version 2 and notes that the trial is used', 'One thread waits forever, but the system runs', 'Version 2 confirms itself after five seconds'],
    runs: 2,
    note: 'This is a limit of the trial today. It notices a crash and a standstill, but not a thread that waits forever. A supervisor that does is tested, and comes next.',
  },
];
