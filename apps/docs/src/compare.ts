/**
 * Auris beside other systems. Each fact about another project comes from its own pages or code,
 * which `sources` names. Where those did not say something, the cell says so: do not fill it in
 * from memory. Change `checked` only after reading the sources again.
 */
export const checked = '28 December 2026';

export const systems = [
  {
    id: 'ariel',
    name: 'Ariel OS',
    kind: 'Threads and async tasks, on many chips',
    what: 'An operating system in Rust for small connected devices. It builds on Embassy and esp-hal, and adds threads and one interface for many boards.',
    ahead: [
      'Runs on Cortex-M, RISC-V and Xtensa chips. Auris runs on one',
      'Wi-Fi, Ethernet over several ways, and Bluetooth LE on many boards',
      'Uses both cores of the RP2040 and the RP235x',
      'Has numbered versions',
    ],
    auris: [
      'Threads of equal priority take turns. In Ariel OS, one runs until it waits',
      'The start, the clock and the drivers of the ESP32 are its own code, without esp-hal',
      'Waiting in an interrupt handler does not compile. In Ariel OS, locking a mutex there panics',
    ],
    them: 'you want Rust and need a network or another chip now.',
    us: 'you want to follow a small system down to the first instruction, on an ESP32.',
    sources: [
      ['Introduction', 'https://ariel-os.github.io/ariel-os/dev/docs/book/introduction.html'],
      ['Threads', 'https://ariel-os.github.io/ariel-os/dev/docs/book/multithreading.html'],
      ['Mutex, in the code', 'https://github.com/ariel-os/ariel-os/blob/main/src/ariel-os-threads/src/sync/mutex.rs'],
      ['ESP32', 'https://ariel-os.github.io/ariel-os/dev/docs/book/chips/esp32-d0wd.html'],
      ['Networking', 'https://ariel-os.github.io/ariel-os/dev/docs/book/networking.html'],
      ['Bootloader', 'https://github.com/ariel-os/ariel-os/tree/main/src/ariel-os-bootloader'],
      ['Roadmap', 'https://github.com/ariel-os/ariel-os/blob/main/ROADMAP.md'],
    ],
  },
  {
    id: 'embassy',
    name: 'Embassy',
    kind: 'Async tasks that share one stack',
    what: 'A framework in Rust built on async. Small tasks share one stack and hand over at each await, instead of threads with a stack each.',
    ahead: [
      'Drivers for the STM32, nRF, RP2040 and other families',
      'A network stack, USB, and Bluetooth through TrouBLE',
      'A bootloader with trial starts, a way back and optional signatures',
    ],
    auris: [
      'An urgent thread interrupts any other. In Embassy, that takes a second executor',
      'A long calculation in one thread does not hold up the more urgent ones',
      'Threads and async tasks in one program. Auris runs the executor of Embassy in a thread of its own',
    ],
    them: 'your program mostly waits for things, and async Rust suits you.',
    us: 'you want threads with priorities, and async tasks beside them.',
    sources: [
      ['Embassy', 'https://embassy.dev/'],
      ['Repository', 'https://github.com/embassy-rs/embassy'],
      ['Executor', 'https://docs.rs/embassy-executor/latest/embassy_executor/'],
      ['Bootloader', 'https://docs.rs/embassy-boot/latest/embassy_boot/'],
      ['esp-rtos', 'https://github.com/esp-rs/esp-hal/tree/main/esp-rtos'],
    ],
  },
  {
    id: 'freertos',
    name: 'FreeRTOS',
    kind: 'A kernel with libraries around it',
    what: 'A real-time kernel in C with libraries around it. It is also the kernel inside ESP-IDF.',
    ahead: [
      'Runs on more than 40 architectures',
      'Open source for twenty years, and versions with long-term support',
      'Can use several cores',
    ],
    auris: [
      'Waiting in an interrupt handler does not compile. FreeRTOS has separate functions for handlers, and you pick the right one',
      'No periodic tick. FreeRTOS has one, and can pause it while nothing runs',
      'Bootloader, board files and the command belong to it. FreeRTOS leaves those to you or to the chip maker',
    ],
    them: 'you write C, or need a kernel that has proved itself in products.',
    us: 'you want Rust to catch mistakes, and the kernel and its tools from one place.',
    sources: [
      ['FreeRTOS', 'https://www.freertos.org/'],
      ['Settings', 'https://github.com/FreeRTOS/FreeRTOS-Kernel/blob/main/examples/template_configuration/FreeRTOSConfig.h'],
      ['Mutexes, in the code', 'https://github.com/FreeRTOS/FreeRTOS-Kernel/blob/main/include/semphr.h'],
      ['Versions', 'https://github.com/FreeRTOS/FreeRTOS-Kernel/releases'],
    ],
  },
  {
    id: 'idf',
    name: 'ESP-IDF',
    kind: "Espressif's own framework",
    what: "Espressif's own framework for its chips: FreeRTOS changed for two cores, with drivers, radio and tools.",
    ahead: [
      'Comes from the maker of the chips, and covers one family after another',
      'Wi-Fi and Bluetooth, both LE and Classic',
      'Updates over a network, with a way back and signatures',
      'Uses both cores of the ESP32, and supports each version for 30 months',
    ],
    auris: [
      'Rust instead of C, and a kernel without a periodic tick',
      'The kernel knows no chip, so it is not tied to one maker',
      'Small enough to read as a whole. Closed libraries come in only with the radio',
    ],
    them: 'you build a product on an Espressif chip today.',
    us: 'you want to learn or shape how the system works, and can wait for the radio.',
    sources: [
      ['Get started', 'https://docs.espressif.com/projects/esp-idf/en/stable/esp32/get-started/index.html'],
      ['Kernel', 'https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/freertos_idf.html'],
      ['Updates', 'https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/ota.html'],
      ['Bluetooth', 'https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/bluetooth/index.html'],
      ['Support', 'https://github.com/espressif/esp-idf/blob/master/SUPPORT_POLICY.md'],
    ],
  },
  {
    id: 'zephyr',
    name: 'Zephyr',
    kind: 'A large system for many boards',
    what: 'A large open real-time system in C, for devices from small microcontrollers to 64-bit processors.',
    ahead: [
      'More than 1,200 boards on over ten architectures',
      'Bluetooth, Wi-Fi, Thread, LoRa, USB and many protocols',
      'Signed updates through MCUboot, and versions with long-term support',
    ],
    auris: [
      'One short board file, checked by the build. Zephyr describes boards with devicetree and Kconfig, which can say far more',
      'Rust from the first instruction. Zephyr is C, with Rust for programs through an extra module',
      'Much smaller, in what it offers and in what there is to learn',
    ],
    them: 'you need many boards, many protocols, or years of support.',
    us: 'you want one small system in Rust, and its limits are fine for you.',
    sources: [
      ['Introduction', 'https://docs.zephyrproject.org/latest/introduction/index.html'],
      ['Scheduling', 'https://docs.zephyrproject.org/latest/kernel/services/scheduling/index.html'],
      ['Mutexes', 'https://docs.zephyrproject.org/latest/kernel/services/synchronization/mutexes.html'],
      ['Updates', 'https://docs.zephyrproject.org/latest/services/device_mgmt/dfu.html'],
      ['Rust', 'https://docs.zephyrproject.org/latest/develop/languages/rust/index.html'],
      ['Async tasks, in the code', 'https://github.com/zephyrproject-rtos/zephyr-lang-rust/blob/main/zephyr/src/embassy.rs'],
      ['Versions', 'https://docs.zephyrproject.org/latest/releases/index.html'],
    ],
  },
  {
    id: 'arduino',
    name: 'Arduino',
    kind: 'One loop and many libraries',
    what: "A simple way to write programs, with an editor and libraries. On the ESP32, Espressif's Arduino core puts it on top of ESP-IDF.",
    ahead: [
      'A very short start: two functions, setup and loop',
      'Libraries for a great many parts, installed from the editor',
      'On the ESP32, also Wi-Fi, Bluetooth and Zigbee',
    ],
    auris: [
      'Several threads with priorities, instead of one loop in which everything waits for its turn',
      'The program names a device, and the build checks its pins',
      'A crash record says which thread failed, and why',
    ],
    them: 'you want to see something move this afternoon.',
    us: 'your project has outgrown one loop, and timing matters.',
    sources: [
      ['Language', 'https://docs.arduino.cc/language-reference/'],
      ['Command line', 'https://docs.arduino.cc/arduino-cli/'],
      ['The loop, in the code', 'https://github.com/arduino/ArduinoCore-avr/blob/master/cores/arduino/main.cpp'],
      ['The loop on the ESP32', 'https://github.com/espressif/arduino-esp32/blob/master/cores/esp32/main.cpp'],
      ['Libraries on the ESP32', 'https://docs.espressif.com/projects/arduino-esp32/en/latest/libraries/index.html'],
    ],
  },
] as const;

/** The comparison with this system already chosen. */
export const besides = (id: string) => `/compare?with=${id}`;

export interface Row {
  what: string;
  /** Why it matters, for a reader who is new to this. */
  why: string;
  /** Auris first, then the others in the order of `systems`. */
  cells: string[];
  /**
   * How far each one is, from 0 to 2, by what a program can use today. Null for one of them: its
   * pages do not say, or it does not apply. Null for the row: a matter of taste.
   */
  score: Array<number | null> | null;
}

export const kernel: Row[] = [
  {
    what: 'Language',
    why: 'Rust finds many memory mistakes while it builds. C has more examples, and more people who know it.',
    cells: ['Rust', 'Rust', 'Rust', 'C', 'C', 'C. Programs also in C++ or Rust', 'C++'],
    score: null,
  },
  {
    what: 'What runs',
    why: 'Threads suit work that computes, and async tasks suit work that waits. With both, you choose for each part.',
    cells: ['Threads and async tasks', 'Threads and async tasks', 'Async tasks', 'Tasks, which are threads', 'Tasks of FreeRTOS', 'Threads. Async tasks through its Rust module', 'One loop. On the ESP32, in a FreeRTOS task'],
    score: [2, 2, 1, 1, 1, 2, 0],
  },
  {
    what: 'Urgent work interrupts the rest',
    why: 'The pump stops now, also while something else is busy.',
    cells: ['Yes', 'Yes', 'Between executors, not within one', 'Yes, a setting', 'Yes', 'Yes, unless a thread is cooperative', 'In the plain loop, only interrupt handlers'],
    score: [2, 2, 1, 2, 2, 2, 0],
  },
  {
    what: 'Equal priority',
    why: 'With turns, one busy thread cannot hold up the others of its rank. Running on until it waits saves a few switches.',
    cells: ['Turns of 10 ms', 'Runs until it waits', 'Runs until it awaits', 'Turns, a setting', 'Turns', 'Turns, a setting', 'Does not apply'],
    score: [2, 1, 1, 2, 2, 2, null],
  },
  {
    what: 'Mutex with priority inheritance',
    why: 'An urgent thread that needs a lock is not held up by less important work.',
    cells: ['Yes', 'Yes', 'Not found in its pages', 'Yes', 'Yes', 'Yes', 'Not in the language'],
    score: [2, 2, null, 2, 2, 2, 0],
  },
  {
    what: 'Periodic tick',
    why: 'A tick wakes the chip again and again, also when there is nothing to do.',
    cells: ['None', 'None', 'None while nothing runs', 'Yes. Can pause when idle', 'Yes, on each core', 'Not needed', 'Not found in its pages'],
    score: [2, 2, 2, 1, 1, 2, null],
  },
  {
    what: 'Memory of the kernel',
    why: 'Memory that is fixed beforehand cannot run out later. All of these can work that way.',
    cells: ['Never allocates', 'Stacks fixed by the build', 'Fixed by the build', 'Fixed or from a heap', 'Fixed or from a heap', 'Fixed or from a heap', 'Not found in its pages'],
    score: [2, 2, 2, 2, 2, 2, null],
  },
  {
    what: 'Second core',
    why: 'Some chips have two processors. A system that uses both can do more at once.',
    cells: ['Not used', 'On RP2040 and RP235x', 'On RP2040 and RP23xx, and on the ESP32 by esp-rtos', 'Yes', 'Yes', 'Yes', 'On the ESP32, from ESP-IDF'],
    score: [0, 1, 2, 2, 2, 2, 2],
  },
  {
    what: 'Waiting in an interrupt handler',
    why: 'It would stop the device. The earlier the mistake shows, the better.',
    cells: ['Does not compile', 'A mutex panics', 'Only async code can await', 'Separate functions for handlers', 'Separate functions for handlers', 'Only calls that do not wait', 'Not found in its pages'],
    score: [2, 1, 2, 1, 1, 1, null],
  },
];

export const ecosystem: Row[] = [
  {
    what: 'Hardware',
    why: 'More chips and boards mean more choice, now and for your next device.',
    cells: ['One chip, the ESP32', 'Cortex-M, RISC-V, Xtensa', 'STM32, nRF, RP2040 and more', 'Over 40 architectures', "Espressif's chips", 'Over 1,200 boards', 'Its own boards, and others through added cores'],
    score: [0, 1, 1, 2, 1, 2, 1],
  },
  {
    what: 'The original ESP32',
    why: 'This is the chip that Auris runs on, but not in its older revisions.',
    cells: ['Yes, from revision 3.0', 'Yes', 'Through esp-hal', 'Through ESP-IDF', 'Yes', 'Yes', 'Yes'],
    score: [1, 2, 2, 2, 2, 2, 2],
  },
  {
    what: 'Bluetooth',
    why: 'What your own program can use today.',
    cells: ['In an example only', 'LE, by board', 'LE, through TrouBLE and others', 'Not part of it', 'LE and Classic', 'LE and Mesh', 'On the ESP32, LE and Classic'],
    score: [0, 2, 2, 0, 2, 2, 2],
  },
  {
    what: 'Wi-Fi and network',
    why: 'What your own program can use today.',
    cells: ['Planned', 'Wi-Fi and Ethernet, by board', 'Network stack, and drivers for some chips', 'TCP/IP library', 'Wi-Fi and Ethernet', 'Wi-Fi, Ethernet, Thread and more', 'On the ESP32, Wi-Fi and Ethernet'],
    score: [0, 2, 2, 1, 2, 2, 2],
  },
  {
    what: 'Updates',
    why: 'A good update is signed, comes over the network, and goes back if it fails.',
    cells: ['Two slots, one trial, way back. By cable. Signatures are tested, and come next', 'Way back, on some chips. By network in development', 'Trial and way back. Signatures optional', 'Not part of the kernel', 'By network, way back, signatures', 'Through MCUboot, signed', 'On the ESP32, by network'],
    score: [1, 1, 2, 0, 2, 2, 1],
  },
  {
    what: 'Tools',
    why: 'Each has a command or an editor of its own. Try which one you like.',
    cells: ['auris', 'laze, on top of cargo', 'cargo and probe-rs', 'Your own build, or CMake', 'idf.py', 'west', 'Arduino IDE or arduino-cli'],
    score: null,
  },
  {
    what: 'Newest version',
    why: 'A released version is a fixed point that you can build a product on.',
    cells: ['No normal release yet', '0.6.0, October 2026', 'Executor 0.10.0', '11.3.3, October 2026', '6.1.1, November 2026', '4.5.1, December 2026', 'ESP32 core 4.0.0, November 2026'],
    score: [0, 1, 1, 2, 2, 2, 2],
  },
  {
    what: 'Long-term support',
    why: 'How long a version gets corrections.',
    cells: ['None', 'Not found in its pages', 'Not found in its pages', 'Two years', '30 months for each version', 'Yes, 3.7 until July 2029', 'Not found in its pages'],
    score: [0, null, null, 2, 2, 2, null],
  },
  {
    what: 'Licence',
    why: 'All are open source. Read the terms before you sell a product.',
    cells: ['MIT or Apache-2.0', 'MIT or Apache-2.0', 'MIT or Apache-2.0', 'MIT', 'Apache-2.0', 'Apache-2.0', 'LGPL-2.1 for the core'],
    score: null,
  },
];

export type Verdict = 'auris' | 'other' | 'even' | 'choice' | 'unknown';

/** Who is ahead in a row: Auris, or the system at this place in `systems`. */
export function verdict({ score }: Row, system: number): Verdict {
  if (!score) return 'choice';
  const [auris, other] = [score[0], score[system + 1]];
  if (auris === null || other === null) return 'unknown';
  return auris === other ? 'even' : auris > other ? 'auris' : 'other';
}

/** Whether a system is among those that are ahead of others in a row. */
export function leads({ score }: Row, cell: number) {
  const known = (score ?? []).filter((each) => each !== null);
  return score?.[cell] === Math.max(...known) && new Set(known).size > 1;
}

export const others = [
  {
    name: 'RTIC',
    url: 'https://rtic.rs/2/book/en/',
    text: 'Rust. The interrupt hardware of the chip does the scheduling, and the compiler rules out deadlocks. For Cortex-M, and most RISC-V chips.',
  },
  {
    name: 'Tock',
    url: 'https://tockos.org/',
    text: 'Rust. Runs several programs that do not trust each other on one chip, and keeps them apart in hardware. For Cortex-M and RISC-V.',
  },
  {
    name: 'RIOT',
    url: 'https://www.riot-os.org/',
    text: 'For the internet of things, with programs in C, C++ or Rust. Threads with priorities, no tick, and more than 300 boards, the ESP32 among them.',
  },
  {
    name: 'Apache NuttX',
    url: 'https://nuttx.apache.org/',
    text: 'Follows POSIX, so programs look much as they do on Linux. From 8-bit to 64-bit, Xtensa included.',
  },
];
