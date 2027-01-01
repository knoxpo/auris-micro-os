import { useState } from 'react';
import { Action, Badge, Columns, Panel, Result, type Tone } from '@/components/kit';

/* `choose`, `select` and `confirm` of `crates/boot/src/lib.rs`, on a flash of two slots. */
type Slot = 'A' | 'B';
interface Selection {
  sequence: number;
  slot: Slot;
  tried: boolean;
  confirmed: boolean;
  rejected: boolean;
}
interface Image {
  version: number;
  damaged: boolean;
}
interface Flash {
  slots: Record<Slot, Image | null>;
  /** The two selection sectors. */
  selections: [Selection | null, Selection | null];
}
type Reason = 'Confirmed' | 'Trial' | 'Fallback';
interface Choice {
  slot: Slot;
  reason: Reason;
}

const other = (slot: Slot): Slot => (slot === 'A' ? 'B' : 'A');
const intact = (flash: Flash, slot: Slot) => {
  const image = flash.slots[slot];
  return image !== null && !image.damaged;
};
const newestFirst = (flash: Flash) =>
  flash.selections
    .filter((selection) => selection !== null)
    .sort((a, b) => b.sequence - a.sequence);

/** Picks the slot to start, and notes the one trial of an update. Changes `flash`. */
function choose(flash: Flash): Choice | null {
  const refused = new Set<Slot>();
  let newestRefused: Slot | undefined;
  let failed: Selection | undefined;
  const start = (slot: Slot, reason: Reason): Choice => {
    if (failed && failed.slot !== slot) failed.rejected = true;
    return { slot, reason };
  };
  for (const selection of newestFirst(flash)) {
    const { slot } = selection;
    if (selection.rejected || (selection.tried && !selection.confirmed)) {
      refused.add(slot);
      newestRefused ??= slot;
      if (!selection.rejected) failed ??= selection;
      continue;
    }
    if (!intact(flash, slot)) continue;
    if (selection.confirmed) return start(slot, 'Confirmed');
    selection.tried = true;
    return start(slot, 'Trial');
  }
  const last = newestRefused ?? 'B';
  const order = [other(last), last];
  const found = [
    ...order.filter((slot) => !refused.has(slot)),
    ...order.filter((slot) => refused.has(slot)),
  ].find((slot) => intact(flash, slot));
  return found ? start(found, 'Fallback') : null;
}

/** Selects a slot for a trial, and keeps the record of the version to go back to. */
function select(flash: Flash, slot: Slot) {
  const current = newestFirst(flash);
  const keep =
    current.find((s) => s.slot !== slot && s.confirmed && !s.rejected) ?? current[0] ?? undefined;
  const place = keep !== undefined && flash.selections[0] === keep ? 1 : 0;
  flash.selections[place] = {
    sequence: current[0] ? current[0].sequence + 1 : 0,
    slot,
    tried: false,
    confirmed: false,
    rejected: false,
  };
}

const reasons: Record<Reason, string> = {
  Confirmed: 'It was selected and has confirmed that it works.',
  Trial: 'This is its one trial. It must confirm, or the next start goes back.',
  Fallback: 'No selection can be used, so this is simply a slot with a good image.',
};

const begin = () => ({
  flash: { slots: { A: { version: 1, damaged: false }, B: null }, selections: [null, null] } as Flash,
  running: { slot: 'A', reason: 'Fallback' } as Choice | null,
  written: 1,
  text: 'Version 1 was written over serial, so nothing is selected yet.',
});

export default function BootSlots() {
  const [state, setState] = useState(begin);
  const { flash, running, text } = state;
  const free = running ? other(running.slot) : 'B';
  const active = newestFirst(flash).find((selection) => !selection.rejected);
  const onTrial =
    running?.reason === 'Trial' && active?.slot === running.slot && !active.confirmed;
  const update = flash.slots[free];
  const waiting = active?.slot === free && !active.tried;

  const act = (change: (next: typeof state) => void) => {
    const next = structuredClone(state);
    change(next);
    setState(next);
  };
  const restart = (before: string) =>
    act((next) => {
      next.running = choose(next.flash);
      next.text = next.running
        ? `${before}The bootloader starts slot ${next.running.slot} (${next.running.reason}). ${reasons[next.running.reason]}`
        : `${before}No slot holds an image that may start. The device needs a new image over serial.`;
    });
  const write = () =>
    act((next) => {
      next.written += 1;
      next.flash.slots[free] = { version: next.written, damaged: false };
      select(next.flash, free);
      next.text = `Version ${next.written} is in slot ${free} and selected for the next start.`;
    });
  const confirm = () =>
    act((next) => {
      const selection = newestFirst(next.flash).find((s) => !s.rejected);
      if (selection) selection.confirmed = true;
      next.text = 'The program has run long enough and confirmed itself. From now on it is the version to go back to.';
    });
  const damage = () =>
    act((next) => {
      const image = next.flash.slots[free];
      if (image) image.damaged = true;
      next.text = `One bit in slot ${free} has changed. Its SHA-256 no longer matches, so it will not start.`;
    });

  const describe = (slot: Slot): [string, Tone] => {
    const image = flash.slots[slot];
    if (!image) return ['Empty', 'idle'];
    if (image.damaged) return ['Damaged', 'off'];
    const selection = newestFirst(flash).find((s) => s.slot === slot);
    if (!selection) return ['Good image, not selected', 'idle'];
    if (selection.rejected) return ['Refused', 'off'];
    if (selection.confirmed) return ['Confirmed', 'on'];
    return selection.tried ? ['On trial', 'warn'] : ['Selected for a trial', 'info'];
  };

  return (
    <div className="grid gap-3">
      <Columns>
        {(['A', 'B'] as const).map((slot) => {
          const [label, tone] = describe(slot);
          const image = flash.slots[slot];
          return (
            <Panel
              key={slot}
              title={`Slot ${slot}`}
              tone={running?.slot === slot ? 'accent' : 'idle'}
              aside={<Badge tone={tone}>{label}</Badge>}
            >
              <p className="text-sm">
                {image ? `Version ${image.version}` : 'No image'}
                {running?.slot === slot && <strong>, running</strong>}
              </p>
            </Panel>
          );
        })}
      </Columns>
      <div className="flex flex-wrap gap-2">
        <Action onClick={write} disabled={!running || onTrial}>
          Write an update to slot {free}
        </Action>
        <Action onClick={damage} disabled={!update || update.damaged || !waiting}>
          Damage it
        </Action>
        <Action onClick={() => restart('')}>Restart</Action>
        <Action onClick={confirm} disabled={!onTrial}>
          Let the trial succeed
        </Action>
        <Action onClick={() => restart('The program hung, and the watchdog reset the chip. ')} disabled={!onTrial}>
          Let the trial hang
        </Action>
        <Action onClick={() => setState(begin())}>Start again</Action>
      </div>
      <Result
        title={running ? `Slot ${running.slot} runs` : 'Nothing runs'}
        tone={running ? (onTrial ? 'warn' : 'on') : 'off'}
      >
        {text}
      </Result>
    </div>
  );
}
