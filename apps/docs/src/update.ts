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
