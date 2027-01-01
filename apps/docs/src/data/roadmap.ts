/** What the page /roadmap shows. The items and their states come from docs/roadmap.md, which decides. */

export type ItemState = 'Done' | 'Partly' | 'Planned';
export interface Phase {
  id: string;
  items: Array<{ title: string; state: ItemState }>;
}

/** The phases in the order of the page, with what the document does not say in a few plain words.
    Auris tells its own story, so it is always "I". */
export const journey = [
  {
    id: 'M0',
    name: 'Facts',
    text: 'Before my first line of code, there were questions that could have ended me: can our own code start the chip, and does the radio leave me enough room?',
    gear: 'A wire outline, and an eye that blinks.',
    main: '26 December 2026',
  },
  {
    id: 'M1',
    name: 'Kernel',
    text: 'My heart: threads that take turns, a clock, and a record of every crash. I run on the ESP32 with only our own code. My test of 24 hours is still to come.',
    gear: 'A heartbeat, and my first layers.',
    main: '27 December 2026',
  },
  {
    id: 'M2',
    name: 'Radio contract',
    text: 'I speak Bluetooth on my own kernel, without the software layer of the manufacturer. An iPhone stayed connected to one of my examples for an hour.',
    gear: 'An antenna.',
    main: '28 December 2026',
  },
  {
    id: 'M3',
    name: 'Boards and SDK',
    text: 'One command takes your project to a running board, and a board file tells me what is wired where. My test bench still waits for its real parts.',
    gear: 'A full body, layer by layer, and contacts to stand on.',
    main: '27 December 2026',
  },
  {
    id: 'M4',
    name: 'Updates by cable',
    text: 'A new version of me has to prove itself, or the last good one comes back, also after a real power cut. For secure boot of the chip, I need a second board.',
    gear: 'A shield, and a backpack with two slots.',
    main: '28 December 2026',
  },
  {
    id: 'M5',
    name: 'Packages and power',
    text: 'I handle serial lines, SPI, PWM and more at once, run drivers in C, take commands while I run, and sleep. My batteries and my marketplace are partly done.',
    gear: 'Muscles, and a belt of battery cells.',
    main: '31 December 2026',
  },
  {
    id: 'Nano and Lite',
    name: 'Two smaller sizes',
    text: 'I also come smaller, for devices with less room. Nano and Lite both run on the ESP32, and Lite also takes signed updates by cable.',
    gear: 'Two small companions.',
    main: '28 December 2026',
  },
  {
    id: 'M6',
    name: 'Connect, over Bluetooth',
    text: 'Your phone will pair with me, come back by itself, and do only what it is allowed to do.',
    gear: 'Radio waves, and a phone at the other end.',
  },
  {
    id: 'M7',
    name: 'Updates over Bluetooth',
    text: 'I will take the same careful updates from a phone, and carry on after a lost connection.',
    gear: 'A rocket pack.',
  },
  {
    id: 'AR',
    name: 'Applications you install',
    text: 'You will install, replace and remove an app, and the rest of me stays as it is. Several will run at once. If one crashes, the others carry on.',
    gear: 'A set of apps.',
  },
  {
    id: 'M8',
    name: 'Release v0.1',
    text: 'My first real release: a pump bench that runs for 24 hours, a guide for newcomers, and every test passed again.',
    gear: 'The badge of v0.1, at full power.',
  },
  {
    id: 'MP',
    name: 'Micro Plus and Edge',
    text: 'After v0.1, I will grow into two bigger sizes, for chips that are strong enough. Micro Plus will use both cores of the ESP32.',
    gear: 'A second core.',
  },
  {
    id: 'AE',
    name: 'Apps that work together',
    text: 'My apps will talk to each other, get their own updates over Bluetooth, and come from a registry. On the ESP32-C6, I will protect my memory from them.',
    gear: 'Lines between my apps.',
  },
  {
    id: 'M9',
    name: 'Connect, beyond Bluetooth',
    text: 'After v0.1, I will learn Wi-Fi first, then Zigbee and Thread, LoRa and cellular.',
    gear: 'An antenna for each way to connect.',
  },
  {
    id: 'M10',
    name: 'Updates for many devices',
    text: 'After v0.1, I will take updates over Wi-Fi, on a few devices first and then on all of them.',
    gear: 'A fleet.',
  },
] as const;

/** The phases and their items, as docs/roadmap.md has them. */
export function phasesOf(markdown: string): Phase[] {
  const phases: Phase[] = [];
  let items: Phase['items'] | undefined;
  for (const line of markdown.split('\n')) {
    if (/^#{1,3} /.test(line)) {
      const id = /^#{2,3} (M\d+|[A-Z]{2}|Nano and Lite)\b(?! to )/.exec(line)?.[1];
      items = id ? [] : undefined;
      if (id && items) phases.push({ id, items });
      continue;
    }
    if (!items) continue;
    const item = /^- \[([ x])\] (.+)/.exec(line);
    if (item) {
      const title = item[2]
        .split(/ (?:Done when|Proof): | The \[| \*[A-Z]/)[0]
        .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
        .replace(/\*\*|`/g, '')
        .replace(/\.$/, '');
      const partly = /\*(Partly done|Being built)\b/.test(item[2]);
      items.push({ title, state: item[1] === 'x' ? 'Done' : partly ? 'Partly' : 'Planned' });
    } else if (/^\s+Partly done:/.test(line)) {
      const last = items.at(-1);
      if (last?.state === 'Planned') last.state = 'Partly';
    }
  }
  const order = journey.map(({ id }): string => id);
  for (const { id, items } of phases) {
    if (!order.includes(id)) throw new Error(`docs/roadmap.md has the phase ${id}, and src/data/roadmap.ts does not`);
    if (!items.length) throw new Error(`The phase ${id} in docs/roadmap.md has no items`);
  }
  const missing = order.filter((id) => !phases.some((phase) => phase.id === id));
  if (missing.length) throw new Error(`docs/roadmap.md has no phase ${missing.join(', ')}`);
  return phases.sort((a, b) => order.indexOf(a.id) - order.indexOf(b.id));
}

export const count = (items: Phase['items'], state: ItemState) => items.filter((item) => item.state === state).length;

/** Planned until something in the phase was started. */
export function stateOf({ items }: Phase): ItemState {
  if (items.every(({ state }) => state === 'Done')) return 'Done';
  return items.every(({ state }) => state === 'Planned') ? 'Planned' : 'Partly';
}
