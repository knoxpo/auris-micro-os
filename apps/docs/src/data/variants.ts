import { settings, type Status } from './status';

/*
 * What each variant holds. The parts of Nano, Lite and Micro are the real layouts on the ESP32, from
 * ports/esp32/chip/src/layout.rs and content/docs/ota/slots.md. Bluetooth is from
 * benchmarks/bluetooth-fa7c9ffdc383.txt. Micro Plus and Edge are a direction, not a decision.
 */
/** A new project, in KiB. */
export const programSize = 41;
export const bluetoothSize = 390.9;
export type Mark = Status | 'Example' | 'Open' | 'No';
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
    comes: [
      'The kernel, with threads, priorities and time',
      'A supervisor that restarts the device when a thread hangs, and two crash records',
      'A program of up to 188 KiB. A new project takes about 40',
      'Tested, and next: about 3 KiB of settings that last',
    ],
    leaves: [
      `Bluetooth and Wi-Fi. The Bluetooth example alone took ${bluetoothSize} KiB, more than all of its flash`,
      'A second slot. A new program replaces the old one, so there is no trial and no way back',
      'Less than 256 KiB. The smallest budget is 32 KiB, and the bootloader alone takes 27',
    ],
    parts: [
      ['Bootloader', 40],
      ['Settings', 8],
      ['Crash records', 8],
      ['Factory data', 8],
      ['The only slot', 192, 'program'],
    ],
    fit: 'This is its real layout. It ran on the first board, which has more flash than that. A chip with only 256 KiB was not tried yet.',
  },
  lite: {
    flash: 1024,
    flashName: '1 MiB',
    devices: 'A thermostat, a controller, a meter',
    lead: 'A bigger program, and an update that can go wrong without harm.',
    comes: [
      'All of Nano, with two slots, one trial and the way back',
      'Signed updates by cable, while the program runs',
      'Two sizes: 1 MiB for programs of up to 444 KiB, and 512 KiB for up to 188 KiB',
    ],
    leaves: [
      `Bluetooth with pairing, and updates from a phone, are open. The example takes ${bluetoothSize} KiB of a slot. Only the largest Lite has room for two such slots, and little is left for your program`,
      'Wi-Fi is open, until its size is measured',
    ],
    parts: [
      ['Bootloader', 56],
      ['Slot choice', 8],
      ['Slot A', 448, 'program'],
      ['Slot B', 448, 'program'],
      ['Settings', 32],
      ['Crash records', 16],
      ['Update and factory data', 16],
    ],
    fit: 'This is the real layout of the larger Lite. Both sizes ran on the first board, which has more flash than that. A smaller chip was not tried yet.',
  },
  micro: {
    flash: 2048,
    flashName: '2 MiB',
    devices: 'A pump, a lock, a wearable',
    lead: 'The first one, with the most room so far. Made for a device with an app.',
    comes: [
      'All of Lite, with larger slots and more crash records',
      `Up to 704 KiB for your program. A new project takes ${programSize}`,
      'Tested, and next: settings that last',
      'Planned for version 0.1: Bluetooth with pairing, and updates from the phone',
    ],
    leaves: ['Wi-Fi beside Bluetooth is open, until its size is measured', 'Large files, sounds and pictures'],
    parts: [
      ['Bootloader', 64],
      ['Slot choice, data', 64],
      ['Slot A', 896, 'program'],
      ['Slot B', 896, 'program'],
      ['Crash records', 64],
      ['Settings', 64],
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
  ['Threads, time and priorities', 'Works', 'Works', 'Works', 'Planned', 'Planned'],
  ['Crash records', 'Works', 'Works', 'Works', 'Planned', 'Planned'],
  ['Two slots and a way back', 'No', 'Works', 'Works', 'Planned', 'Planned'],
  ['Settings that last', settings, settings, settings, 'Planned', 'Planned'],
  ['A supervisor for threads that hang', 'Works', 'Works', 'Works', 'Planned', 'Planned'],
  ['Rescue by cable, if no program starts', 'Works', 'Works', 'Works', 'Planned', 'Planned'],
  ['Signed updates by cable', 'No', 'Works', 'Works', 'Planned', 'Planned'],
  ['Bluetooth with pairing', 'No', 'Open', 'Example', 'Planned', 'Planned'],
  ['Updates from a phone', 'No', 'Open', 'Planned', 'Planned', 'Planned'],
  ['Wi-Fi', 'No', 'Open', 'Open', 'Planned', 'Planned'],
  ['Room for logs and files', 'No', 'Open', 'Open', 'Planned', 'Planned'],
  ['Several radios at once', 'No', 'No', 'Open', 'Open', 'Planned'],
];
