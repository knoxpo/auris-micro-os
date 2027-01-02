import { useState } from 'react';
import { Choice, Panel } from '@/components/kit';

type Kind = 'program' | 'system' | 'chip' | 'free';
interface Region {
  name: string;
  start: number;
  end: number;
  kind: Kind;
  text: string;
}

/* Flash: `MICRO` in ports/esp32/chip/src/layout.rs, `written` and `kept` in tools/pack, and `AREA`
   in ports/esp32/kernel/src/crash.rs. Memory: auris-memory.x and docs/esp32-memory.md. */
const maps: Record<'flash' | 'memory', Region[]> = {
  flash: [
    { name: 'Reserved', start: 0, end: 0x1000, kind: 'chip', text: 'The chip looks for the bootloader behind it. auris flash does not write here.' },
    { name: 'Bootloader', start: 0x1000, end: 0x1_0000, kind: 'system', text: 'Checks the slots and starts one of them. The build allows it 48 KiB.' },
    { name: 'Slot choice', start: 0x1_0000, end: 0x1_2000, kind: 'system', text: 'Two sectors, used in turn, that say which slot was selected last.' },
    { name: 'Calibration and factory data', start: 0x1_2000, end: 0x2_0000, kind: 'free', text: 'Kept for radio calibration, factory data and the progress of an update. 4 KiB at 0x019000 are for tests, and the rest is reserved. auris flash leaves it alone.' },
    { name: 'Slot A', start: 0x2_0000, end: 0x10_0000, kind: 'program', text: 'A program, up to 704 KiB. The last sector holds its length, version and SHA-256.' },
    { name: 'Slot B', start: 0x10_0000, end: 0x1E_0000, kind: 'program', text: 'The same for a second version.' },
    { name: 'Settings', start: 0x1E_0000, end: 0x1F_0000, kind: 'free', text: 'Set aside for settings and pairing keys. Only storage-test uses it yet.' },
    { name: 'Crash records', start: 0x1F_0000, end: 0x20_0000, kind: 'system', text: '16 sectors with one record each. The newest replaces the oldest.' },
    { name: 'Volumes', start: 0x20_0000, end: 0x40_0000, kind: 'free', text: 'Set aside for volumes with files or raw data. Only volume-test uses it yet.' },
  ],
  memory: [
    { name: "ROM's data", start: 0x3ffa_e000, end: 0x3ffb_0000, kind: 'chip', text: 'Data of the ROM.' },
    { name: 'Bluetooth controller', start: 0x3ffb_0000, end: 0x3ffc_0000, kind: 'chip', text: 'Kept free for the controller. It is ordinary memory until that uses it.' },
    { name: 'Main data RAM', start: 0x3ffc_0000, end: 0x3ffe_0000, kind: 'program', text: 'Variables and thread stacks. The main stack gets what is left.' },
    { name: "ROM's data and stacks", start: 0x3ffe_0000, end: 0x3ffe_7e30, kind: 'chip', text: 'Data and stacks of the ROM for both cores. Auris uses 11 KiB of it to report exceptions.' },
    { name: 'Upper data RAM', start: 0x3ffe_7e30, end: 0x4000_0000, kind: 'program', text: 'For large buffers.' },
    { name: 'Cache of core 0', start: 0x4007_0000, end: 0x4007_8000, kind: 'chip', text: 'Holds the code that was last read from flash.' },
    { name: "Bootloader's memory", start: 0x4007_8000, end: 0x4008_0000, kind: 'system', text: 'The bootloader runs here. It becomes the cache of the second core, which Auris does not use yet.' },
    { name: 'Vectors', start: 0x4008_0000, end: 0x4008_0400, kind: 'system', text: 'Where the processor jumps for interrupts and exceptions.' },
    { name: 'Instruction RAM', start: 0x4008_0400, end: 0x400a_0000, kind: 'program', text: 'Code that has to run while flash is written, such as the kernel.' },
    { name: 'RTC memory', start: 0x5000_0000, end: 0x5000_2000, kind: 'system', text: 'Survives a reset, but not a power cut. Crash records use the first 716 bytes.' },
  ],
};

const kinds: Record<Kind, string> = {
  program: 'For the program',
  system: 'For Auris',
  chip: 'Taken by the chip',
  free: 'Set aside or unused',
};
const colours: Record<Kind, string> = {
  program: 'var(--color-fd-primary)',
  system: 'var(--au-on)',
  chip: 'var(--color-fd-muted-foreground)',
  free: 'transparent',
};
const address = (value: number, digits: number) =>
  `0x${value.toString(16).toUpperCase().padStart(digits, '0')}`;
const size = (bytes: number) =>
  bytes % 1024 === 0 ? `${bytes / 1024} KiB` : `${bytes.toLocaleString('en')} bytes`;

export default function Esp32Memory() {
  const [map, setMap] = useState<keyof typeof maps>('flash');
  const [chosen, setChosen] = useState('Slot A');
  const regions = maps[map];
  const region = regions.find((entry) => entry.name === chosen) ?? regions[0];
  const digits = map === 'flash' ? 6 : 8;
  return (
    <div className="grid gap-3">
      <Choice
        label="Show"
        options={[
          ['flash', 'Flash, 4 MiB'],
          ['memory', 'Memory'],
        ]}
        value={map}
        onChange={(next) => {
          setMap(next);
          setChosen(next === 'flash' ? 'Slot A' : 'Main data RAM');
        }}
      />
      <div className="grid gap-1">
        {regions.map((entry) => (
          <button
            key={entry.name}
            type="button"
            className="au-region"
            aria-pressed={entry === region}
            onClick={() => setChosen(entry.name)}
            onMouseEnter={() => setChosen(entry.name)}
            // Not to scale, or the smallest regions would vanish next to 2 MiB.
            style={{
              minHeight: `${1.75 + Math.log2((entry.end - entry.start) / 1024 + 1) * 0.12}rem`,
              borderInlineStartColor: colours[entry.kind],
            }}
          >
            <code>{address(entry.start, digits)}</code>
            <span>{entry.name}</span>
            <span className="text-end text-fd-muted-foreground">
              {size(entry.end - entry.start)}
            </span>
          </button>
        ))}
      </div>
      <div role="status">
        <Panel title={region.name} tone="accent" aside={<span className="text-xs">{kinds[region.kind]}</span>}>
          <p className="font-mono text-xs">
            {address(region.start, digits)} to {address(region.end, digits)}, {size(region.end - region.start)}
          </p>
          <p className="text-sm">{region.text}</p>
        </Panel>
      </div>
    </div>
  );
}
