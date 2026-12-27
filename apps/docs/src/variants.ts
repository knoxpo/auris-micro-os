/*
 * What each variant is meant to hold. The sizes of the parts are measured or laid down for the ESP32:
 * the flash layout in content/docs/ota/slots.md, the program from the build report of a new project,
 * and Bluetooth from benchmarks/bluetooth-fa7c9ffdc383.txt. Only Micro exists. The rest is a
 * direction that follows from these sizes, not a decision.
 */
/** A new project, in KiB. */
export const programSize = 80;
export const bluetoothSize = 390.9;
export type Mark = 'Works' | 'Planned' | 'Open' | 'No';
type Id = 'nano' | 'lite' | 'micro' | 'micro-plus' | 'edge';

export interface Variant {
  /** The flash that is drawn, in KiB: the upper end of the budget, or the lower where it has none. */
  flash: number;
  flashName: string;
  devices: string;
  lead: string;
  comes: string[];
  leaves: string[];
  parts: Array<[name: string, size: number, kind?: 'program' | 'free']>;
  fit: string;
}

export const variants: Record<Id, Variant> = {
  nano: {
    flash: 256,
    flashName: '256 KiB',
    devices: 'A switch, a sensor, a small motor',
    lead: 'One job, done on time. For a device that never needs to talk to a phone.',
    comes: ['The kernel, with threads, priorities and time', 'Drivers for pins and for the parts on the board', 'Updates by cable'],
    leaves: [
      `Bluetooth and Wi-Fi. The Bluetooth example alone took ${bluetoothSize} KiB, more than all of its flash`,
      'A second slot is open. It depends on how small the program gets',
    ],
    parts: [
      ['Bootloader', 64],
      ['Crash records', 64],
      ['Program', programSize, 'program'],
      ['Free', 128 - programSize, 'free'],
    ],
    fit: `A new project takes ${programSize} KiB on the first board today. That fits the largest Nano, but not one with 32 KiB. For that, it still has to shrink.`,
  },
  lite: {
    flash: 1024,
    flashName: '1 MiB',
    devices: 'A thermostat, a controller, a meter',
    lead: 'A bigger program, and an update that can go wrong without harm.',
    comes: ['All of Nano', 'Two slots, one trial and the way back', 'Room for settings that last'],
    leaves: [
      `Bluetooth with pairing, and updates from a phone, are open. The example takes ${bluetoothSize} KiB of a slot. Only the largest Lite has room for two such slots, and little is left for your program`,
      'Wi-Fi is open, until its size is measured',
    ],
    parts: [
      ['Bootloader', 64],
      ['Slot choice', 8],
      ['Slot A', 444, 'program'],
      ['Slot B', 444, 'program'],
      ['Crash records', 64],
    ],
    fit: 'Two slots of 444 KiB would fit in the largest Lite. Settings would take a little of that.',
  },
  micro: {
    flash: 2048,
    flashName: '2 MiB',
    devices: 'A pump, a lock, a wearable',
    lead: 'The first one, and the one that you can use now. Made for a device with an app.',
    comes: [
      'All of Lite, and it runs today: kernel, crash records, two slots',
      'Up to 704 KiB for your program',
      'Planned for version 0.1: Bluetooth with pairing, and updates from the phone',
    ],
    leaves: ['Wi-Fi beside Bluetooth is open, until its size is measured', 'Large files, sounds and pictures'],
    parts: [
      ['Bootloader', 64],
      ['Slot choice, data', 64],
      ['Slot A', 896, 'program'],
      ['Slot B', 896, 'program'],
      ['Crash records', 64],
      ['Free', 64, 'free'],
    ],
    fit: 'This is the real layout on the first board. Each slot has 896 KiB, and the build allows a program 704 KiB of it.',
  },
  'micro-plus': {
    flash: 4096,
    flashName: '4 MiB',
    devices: 'A speaker, a small display, a camera trigger',
    lead: 'The same system, where the product outgrows 2 MiB.',
    comes: ['All of Micro', 'Bluetooth and Wi-Fi in one program', 'Larger slots, and room for logs and files'],
    leaves: ['Nothing because of its flash. Memory decides what can run at once', 'A first board is not chosen yet'],
    parts: [
      ['Layout of Micro', 1984, 'program'],
      ['Free', 2112, 'free'],
    ],
    fit: 'Drawn at 4 MiB, the smallest Micro Plus. The whole of Micro takes about half of it, and the rest is there to grow.',
  },
  edge: {
    flash: 32768,
    flashName: '32 MiB',
    devices: 'A gateway, a panel, a machine controller',
    lead: 'For the device that the smaller ones report to.',
    comes: ['All of Micro Plus', 'Several radios side by side, as a gateway', 'Room to keep data on the device'],
    leaves: ['Linux and its programs. It stays the same small system', 'A first board is not chosen yet'],
    parts: [
      ['Micro', 1984, 'program'],
      ['Free', 30784, 'free'],
    ],
    fit: 'Drawn at 32 MiB, the smallest Edge. The whole of Micro is the small bar on the left.',
  },
};

/** The variants side by side, in the order Nano, Lite, Micro, Micro Plus, Edge. */
export const compared: Array<[what: string, ...marks: Mark[]]> = [
  ['Threads, time and priorities', 'Planned', 'Planned', 'Works', 'Planned', 'Planned'],
  ['Crash records', 'Planned', 'Planned', 'Works', 'Planned', 'Planned'],
  ['Two slots and a way back', 'Open', 'Planned', 'Works', 'Planned', 'Planned'],
  ['Bluetooth with pairing', 'No', 'Open', 'Planned', 'Planned', 'Planned'],
  ['Updates from a phone', 'No', 'Open', 'Planned', 'Planned', 'Planned'],
  ['Wi-Fi', 'No', 'Open', 'Open', 'Planned', 'Planned'],
  ['Room for logs and files', 'No', 'Open', 'Open', 'Planned', 'Planned'],
  ['Several radios at once', 'No', 'No', 'Open', 'Open', 'Planned'],
];
