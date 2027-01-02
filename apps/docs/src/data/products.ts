export const repository = 'https://github.com/knoxpo/auris-micro-os';
/** Where the documentation is published. */
export const site = 'https://auris.knoxpo.com';

/** The products, each with a page of its own beside the documentation. A `part` belongs to Micro OS, and is in its menu. */
export const products = [
  {
    name: 'Auris Micro OS',
    url: '/micro-os',
    docs: '/docs',
    title: 'Auris Micro OS: a system that keeps time',
    description:
      'A small real-time operating system in Rust. The most urgent thread always runs, and one family is meant for five sizes of device.',
    short: 'The whole system: kernel, package, drivers and boards.',
  },
  {
    name: 'Auris Kernel',
    url: '/micro-os/kernel',
    part: true,
    menu: 'Threads, time, and ways to work together.',
    docs: '/docs/kernel',
    title: 'Auris Kernel: the base that everything stands on',
    description:
      'The kernel decides which thread runs, wakes those that wait, and keeps the time. It knows no chip and never allocates memory.',
    short: 'Threads, time, and ways to work together.',
  },
  {
    name: 'Auris Drivers',
    url: '/micro-os/drivers',
    part: true,
    menu: 'Buttons, lights and sensors, by their name.',
    docs: '/docs/drivers',
    title: 'Auris Drivers: name the part, not the pin',
    description:
      'Drivers for the parts that you connect. The board file says how a part is wired, and the program uses it by its name. Tested with simulated parts so far.',
    short: 'Buttons, lights and sensors, by their name.',
  },
  {
    name: 'CLI',
    url: '/micro-os/cli',
    part: true,
    menu: 'Create, build, flash and watch a project.',
    docs: '/docs/cli',
    title: 'Auris CLI: one command, from idea to board',
    description:
      'The auris command creates a project, builds it, writes it to the board and shows what it prints. Try it in the browser.',
    short: 'Create, build, flash and watch a project.',
  },
  {
    name: 'Auris Connect',
    url: '/micro-os/connect',
    part: true,
    menu: 'Connections to phones and other devices.',
    chip: 'In development',
    docs: '/docs/connect',
    title: 'Auris Connect: six ways to reach a device',
    description:
      'How Auris devices will connect: Bluetooth LE and Classic, Wi-Fi, Zigbee and Thread, LoRa and cellular, step by step. In development: a phone can pair with an example, but not with your own program yet.',
    short: 'Connections to phones and other devices. In development.',
  },
  {
    name: 'Auris OTA',
    url: '/micro-os/ota',
    part: true,
    menu: 'Two slots, one trial, and a way back.',
    docs: '/docs/ota',
    title: 'Auris OTA: updates that have to prove themselves',
    description:
      'Two slots and one trial for each new version. If it fails, the last good one comes back. Signed updates come by cable today.',
    short: 'Two slots, one trial, and a way back.',
  },
  {
    name: 'Auris OS',
    url: '/os',
    chip: 'Coming soon',
    docs: '/micro-os',
    title: 'Auris OS: coming soon',
    description:
      'An operating system with a kernel of its own, beside Auris Micro OS for small devices. Coming soon. See the vision for its desktop.',
    short: 'An operating system with a kernel of its own. Coming soon.',
  },
  {
    name: 'Auris Packages',
    url: '/packages',
    docs: '/docs/sdk/package',
    title: 'Auris Packages: build on what is already there',
    description:
      'Drivers, libraries and app parts that a project will be able to add. How packages work, what is there today, and what is still to come.',
    short: 'Drivers, libraries and app parts to build on.',
  },
  {
    name: 'Auris Marketplace',
    url: '/marketplace',
    docs: '/packages',
    title: 'Auris Marketplace: coming soon',
    description:
      'One place to find packages for Auris, and to bring them to your devices. Coming soon.',
    short: 'One place to find packages. Coming soon.',
  },
] as const;

/** The parts of Micro OS, and the products that are at the top of the menu. */
export const parts = products.filter((product) => 'part' in product);
export const domains = products.filter((product) => !('part' in product));

/** Where the pages of the parts were before. Links to those addresses still work. */
export const moved = parts.map(({ url, title, description }) => ({ from: url.replace('/micro-os', ''), url, title, description }));

export type ProductName = (typeof products)[number]['name'];

/** Not a product, so it is in the footer and not in the menu. */
export const comparePage = {
  url: '/compare',
  title: 'How Auris compares: Ariel OS, Embassy, FreeRTOS, ESP-IDF, Zephyr and Arduino',
  description:
    'Auris Micro OS beside other systems for small devices: the kernels, the hardware, radio, updates and tools, and when to take which.',
};

export const installPage = {
  url: '/install',
  title: 'Install Auris: the command for macOS, Linux and Windows',
  description:
    'How to get the auris command with one line, on macOS, Linux and Windows.',
};

export const aboutPage = {
  url: '/about',
  title: 'About Auris: the vision, the name and the plan',
  description:
    'Why Auris exists, what Adaptive Unified Runtime for Integrated Systems means, how the vision becomes work, and how to contribute or support it.',
};

export const roadmapPage = {
  url: '/roadmap',
  title: 'Auris roadmap: what is done, and what comes next',
  description:
    'The way of Auris Micro OS, phase by phase: what works today, what is being built, and what is planned, up to the first release and beyond.',
};
