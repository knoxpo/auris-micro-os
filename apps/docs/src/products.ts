export const repository = 'https://github.com/knoxpo/auris-micro-os';

/** The products, each with a page of its own beside the documentation. */
export const products = [
  {
    name: 'Auris Micro OS',
    url: '/micro-os',
    docs: '/docs',
    title: 'Auris Micro OS: a system that keeps time',
    description:
      'A small real-time operating system in Rust. The most urgent thread always runs, and one family is planned for five sizes of device.',
    short: 'The whole system: kernel, package, drivers and boards.',
  },
  {
    name: 'Auris Kernel',
    url: '/kernel',
    docs: '/docs/kernel',
    title: 'Auris Kernel: the base that everything stands on',
    description:
      'The kernel decides which thread runs, wakes those that wait, and keeps the time. It knows no chip and never allocates memory.',
    short: 'Threads, time, and ways to work together.',
  },
  {
    name: 'Auris Drivers',
    url: '/drivers',
    docs: '/docs/drivers',
    title: 'Auris Drivers: name the part, not the pin',
    description:
      'Drivers for the parts that you connect. The board file says how a part is wired, and the program uses it by its name. Tested with simulated parts so far.',
    short: 'Buttons, lights and sensors, by their name.',
  },
  {
    name: 'CLI',
    url: '/cli',
    docs: '/docs/cli',
    title: 'Auris CLI: one command, from idea to board',
    description:
      'The auris command creates a project, builds it, writes it to the board and shows what it prints. Try it in the browser.',
    short: 'Create, build, flash and watch a project.',
  },
  {
    name: 'Auris Connect',
    url: '/connect',
    docs: '/docs/connect',
    title: 'Auris Connect: six ways to reach a device',
    description:
      'How Auris devices will connect: Bluetooth LE and Classic, Wi-Fi, Zigbee and Thread, LoRa and cellular, step by step. In development: a phone can pair with an example, but not with your own program yet.',
    short: 'Connections to phones and other devices. In development.',
  },
  {
    name: 'Auris OTA',
    url: '/ota',
    docs: '/docs/ota',
    title: 'Auris OTA: updates that have to prove themselves',
    description:
      'Two slots and one trial for each new version. If it fails, the last good one comes back. Images come over serial today.',
    short: 'Two slots, one trial, and a way back.',
  },
  {
    name: 'Auris Packages',
    url: '/packages',
    docs: '/docs/sdk/package',
    title: 'Auris Packages: build on what is already there',
    description:
      'Drivers, libraries and app parts that a project will be able to add. Planned: how packages will work, and what is there today to build on.',
    short: 'Drivers, libraries and app parts to build on. Planned.',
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
    'How to get the auris command: build it from the repository today, and install it with one line once the first preview is out.',
};
