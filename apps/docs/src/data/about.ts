import type { journey } from './roadmap';

type PhaseId = (typeof journey)[number]['id'];

/** Donations. Set `open` to true once GitHub shows the page at `url`, and not before: the button would lead nowhere. */
export const support = { url: 'https://github.com/sponsors/knoxpo', open: false };

/** The tickets that anyone can start with. */
export const tickets = 'https://github.com/orgs/knoxpo/projects/2/views/3';

/** What the vision promises, and the phases of the roadmap that build it. The states of the phases come from docs/roadmap.md. */
export const promises: Array<{ title: string; today: string; next: string; phases: PhaseId[] }> = [
  {
    title: 'It reacts in time',
    today: 'The most urgent thread always runs. This works on the ESP32, and is measured there.',
    next: 'A pump bench that runs for 24 hours.',
    phases: ['M1', 'M8'],
  },
  {
    title: 'It survives a bad update',
    today: 'A new version comes by cable and gets one trial. If it fails, the last good one comes back.',
    next: 'The same from a phone, and then over Wi-Fi for many devices.',
    phases: ['M4', 'M7', 'M10'],
  },
  {
    title: 'It can tell why it failed',
    today: 'A crash record survives the restart. It names the thread that failed, and the reason.',
    next: 'More to ask a running device, such as its settings.',
    phases: ['M1', 'M4', 'M5'],
  },
  {
    title: 'It fits the device',
    today: 'The smaller sizes Nano and Lite run on the ESP32. The kernel also builds for RISC-V.',
    next: 'A second chip on a real board, after v0.1.',
    phases: ['M3', 'Nano and Lite'],
  },
  {
    title: 'It can be reached',
    today: 'An iPhone stayed connected to an example for an hour.',
    next: 'Bluetooth for your own program, then Wi-Fi and other radios.',
    phases: ['M2', 'M6', 'M9'],
  },
  {
    title: 'It is pleasant to build with',
    today: 'One command takes a new project to a running board.',
    next: 'Packages from a marketplace, and a first normal release.',
    phases: ['M3', 'M5', 'M8'],
  },
];
