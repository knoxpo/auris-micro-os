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
    kind: 'A Rust system for many chips',
    what: 'An operating system in Rust for small connected devices. It builds on Embassy, and one program can run on many boards.',
    ahead: [
      'Runs on many chips from several makers. Auris runs on one',
      'Wi-Fi, Ethernet and Bluetooth on many boards',
      'Uses both processors on some chips',
      'Has numbered versions',
    ],
    auris: [
      'Equally important jobs take turns. In Ariel OS, one runs until it pauses',
      'The start, the clock and the drivers of the ESP32 are its own code, not taken from another project',
      'Some code that would freeze the device is refused while you build. In Ariel OS, it stops the device when it runs',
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
      ['Saving power', 'https://ariel-os.github.io/ariel-os/dev/docs/book/print.html'],
    ],
  },
  {
    id: 'embassy',
    name: 'Embassy',
    kind: 'Many small tasks in Rust',
    what: 'A framework in Rust. A program is made of many small tasks, and each lets the others run whenever it has to wait.',
    ahead: [
      'Runs on STM32, nRF, RP2040 and other chips',
      'Networking, USB, and Bluetooth through an added package',
      'Made for long battery life',
    ],
    auris: [
      'Urgent work interrupts the rest by itself. In Embassy, you set up a second group of tasks for that',
      'A long calculation does not hold up more urgent work',
      'You can use the small tasks of Embassy inside Auris too, beside its own threads',
    ],
    them: 'your program mostly waits for things, or has to live on a battery.',
    us: 'some of your work is urgent, and some of it takes long.',
    sources: [
      ['Embassy', 'https://embassy.dev/'],
      ['Repository', 'https://github.com/embassy-rs/embassy'],
      ['Executor', 'https://docs.rs/embassy-executor/latest/embassy_executor/'],
      ['Bootloader', 'https://docs.rs/embassy-boot/latest/embassy_boot/'],
      ['Watchdog, in the code', 'https://github.com/embassy-rs/embassy/tree/main/embassy-stm32/src/wdg'],
      ['esp-rtos', 'https://github.com/esp-rs/esp-hal/tree/main/esp-rtos'],
    ],
  },
  {
    id: 'freertos',
    name: 'FreeRTOS',
    kind: 'The well-known kernel in C',
    what: 'A real-time kernel in C with libraries around it. It is also the kernel inside ESP-IDF.',
    ahead: [
      'Runs on more than 40 kinds of processor',
      'Open source for twenty years, and versions with long-term support',
      'Can use several processors at once',
    ],
    auris: [
      'The build refuses some code that would freeze the device. In FreeRTOS, you have to pick the right function yourself',
      'It wakes only when there is something to do. FreeRTOS wakes at a fixed beat, and can pause it while nothing runs',
      'Safe updates, crash records and the tools belong to it. FreeRTOS leaves those to you or to the chip maker',
    ],
    them: 'you write C, or need a kernel that has proved itself in products.',
    us: 'you want Rust to catch mistakes, and the kernel and its tools from one place.',
    sources: [
      ['FreeRTOS', 'https://www.freertos.org/'],
      ['Settings', 'https://github.com/FreeRTOS/FreeRTOS-Kernel/blob/main/examples/template_configuration/FreeRTOSConfig.h'],
      ['Mutexes, in the code', 'https://github.com/FreeRTOS/FreeRTOS-Kernel/blob/main/include/semphr.h'],
      ['Versions', 'https://github.com/FreeRTOS/FreeRTOS-Kernel/releases'],
      ['Libraries', 'https://github.com/FreeRTOS/FreeRTOS'],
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
      'Uses both processors of the ESP32, and looks after each version for 30 months',
    ],
    auris: [
      'Rust instead of C, so that many mistakes show up while you build',
      'The kernel is not tied to one chip maker',
      'Small enough to read as a whole. Closed libraries come in only with the radio',
    ],
    them: 'you build a product on an Espressif chip today.',
    us: 'you want to learn or shape how the system works, and can wait for the radio.',
    sources: [
      ['Get started', 'https://docs.espressif.com/projects/esp-idf/en/stable/esp32/get-started/index.html'],
      ['Kernel', 'https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/freertos_idf.html'],
      ['Updates', 'https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/ota.html'],
      ['Crash reports', 'https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-guides/core_dump.html'],
      ['Watchdogs', 'https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/wdts.html'],
      ['Sleep', 'https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/sleep_modes.html'],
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
      'Runs on more than 1,200 boards',
      'Bluetooth, Wi-Fi, Thread, LoRa, USB and many protocols',
      'Signed updates over a network, and versions that are looked after for years',
    ],
    auris: [
      'One short file says what is wired where. In Zephyr, that takes more to learn, and can say far more',
      'Rust throughout. Zephyr is C, with Rust for programs as an extra',
      'Much smaller, in what it offers and in what there is to learn',
    ],
    them: 'you need many boards, many protocols, or years of support.',
    us: 'you want one small system in Rust, and its limits are fine for you.',
    sources: [
      ['Introduction', 'https://docs.zephyrproject.org/latest/introduction/index.html'],
      ['Scheduling', 'https://docs.zephyrproject.org/latest/kernel/services/scheduling/index.html'],
      ['Mutexes', 'https://docs.zephyrproject.org/latest/kernel/services/synchronization/mutexes.html'],
      ['Updates', 'https://docs.zephyrproject.org/latest/services/device_mgmt/dfu.html'],
      ['Updates over a network', 'https://docs.zephyrproject.org/latest/services/device_mgmt/ota.html'],
      ['Crash reports', 'https://docs.zephyrproject.org/latest/services/debugging/coredump.html'],
      ['Watchdog', 'https://docs.zephyrproject.org/latest/services/task_wdt/index.html'],
      ['Saving power', 'https://docs.zephyrproject.org/latest/services/pm/system.html'],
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
      'Several things at once, and urgent work first. In one loop, everything waits for its turn',
      'The build checks your wiring, and refuses a pin that cannot work',
      'It notices a part that hangs, restarts, and notes which one it was',
    ],
    them: 'you want to see something move this afternoon.',
    us: 'your project has outgrown one loop, and timing matters.',
    sources: [
      ['Language', 'https://docs.arduino.cc/language-reference/'],
      ['Command line', 'https://docs.arduino.cc/arduino-cli/'],
      ['The loop, in the code', 'https://github.com/arduino/ArduinoCore-avr/blob/master/cores/arduino/main.cpp'],
      ['The loop on the ESP32', 'https://github.com/espressif/arduino-esp32/blob/master/cores/esp32/main.cpp'],
      ['Libraries on the ESP32', 'https://docs.espressif.com/projects/arduino-esp32/en/latest/libraries/index.html'],
      ['Settings on the ESP32', 'https://github.com/espressif/esp32-arduino-lib-builder/blob/master/configs/defconfig.common'],
      ['Updates on the ESP32', 'https://github.com/espressif/arduino-esp32/blob/master/cores/esp32/esp32-hal-misc.c'],
      ['Sleep on the ESP32', 'https://docs.espressif.com/projects/arduino-esp32/en/latest/api/deepsleep.html'],
    ],
  },
] as const;

/** The comparison with this system already chosen. */
export const besides = (id: string) => `/compare?with=${id}`;

export interface Row {
  /** A question that somebody who builds a device would ask, without words from inside a kernel. */
  what: string;
  /** Why it matters, with a moment from daily life where one fits. */
  why: string;
  /** Auris first, then the others in the order of `systems`. */
  cells: string[];
  /**
   * How far each one is, from 0 to 2, by what a program can use today. Null for one of them: its
   * pages do not say, or it does not apply. Null for the row: a matter of taste.
   */
  score: Array<number | null> | null;
}

/** What a program can do. The questions are those of somebody who builds a device, not a kernel. */
export const device: Row[] = [
  {
    what: 'Which chips and boards can I use?',
    why: 'More choice, now and for your next device.',
    cells: ['One chip so far: the ESP32, from revision 3.0', 'Many, from several makers', 'Many: STM32, nRF, RP2040 and more', 'Over 40 kinds of processor', "Espressif's chips", 'Over 1,200 boards', 'Its own boards, and many others through added cores'],
    score: [0, 1, 1, 2, 1, 2, 1],
  },
  {
    what: 'Can it do several things at once?',
    why: 'Read a sensor, update a screen and watch a button, each as its own piece of the program.',
    cells: ['Yes', 'Yes', 'Yes', 'Yes', 'Yes', 'Yes', 'Not in the plain loop: one thing after another'],
    score: [2, 2, 2, 2, 2, 2, 0],
  },
  {
    what: 'Does urgent work go first?',
    why: 'Somebody presses stop. The pump should stop now, also while the screen is being drawn.',
    cells: ['Yes, at once', 'Yes, at once', 'Yes, if you set up a second group of tasks', 'Yes, at once', 'Yes, at once', 'Yes, at once', 'Not in the plain loop'],
    score: [2, 2, 1, 2, 2, 2, 0],
  },
  {
    what: 'Does everyone get a turn?',
    why: 'Two jobs are equally important, and one takes long. The other should not have to wait for its end.',
    cells: ['Yes, they swap every 10 ms', 'No, one runs until it pauses', 'No, one runs until it pauses', 'Yes, a setting', 'Yes', 'Yes, a setting', 'No, one runs until it ends'],
    score: [2, 0, 0, 2, 2, 2, 0],
  },
  {
    what: 'Can it save battery?',
    why: 'A device that runs on a battery should sleep deeply between two jobs.',
    cells: ['A little: the processor rests while it waits. Deep sleep is not there yet', 'A little: the processor rests while it waits', 'Yes, made for long battery life', 'Partly: it can rest longer. Deep sleep depends on the chip', 'Yes, light and deep sleep', 'Yes, it picks how deep to sleep', 'On the ESP32, deep sleep'],
    score: [0, 0, 2, 1, 2, 2, 2],
  },
  {
    what: 'Does it use both processors of a chip?',
    why: 'Some chips, such as the ESP32, have two. Using both gets more done in the same time.',
    cells: ['No, only one', 'On some chips', 'On some chips', 'Yes', 'Yes', 'Yes', 'On the ESP32'],
    score: [0, 1, 1, 2, 2, 2, 2],
  },
  {
    what: 'Can it use Bluetooth?',
    why: 'To talk to a phone nearby. This is about what your own program can use today.',
    cells: ['Not yet, only in an example', 'Yes, on many boards', 'Yes, through added packages', 'Not part of it', 'Yes', 'Yes', 'Yes, on the ESP32'],
    score: [0, 2, 2, 0, 2, 2, 2],
  },
  {
    what: 'Can it use Wi-Fi?',
    why: 'To reach your network and the internet.',
    cells: ['Not yet, planned', 'Yes, on many boards', 'Yes, on some chips', 'Networking yes. Wi-Fi comes from the chip maker', 'Yes', 'Yes', 'Yes, on the ESP32'],
    score: [0, 2, 2, 1, 2, 2, 2],
  },
  {
    what: 'Are there ready-made drivers?',
    why: 'A driver is the code for a part that you connect, such as a sensor or a display.',
    cells: ['Five, not yet tried with real parts. Many Rust drivers fit too', 'Some, and many Rust drivers fit', 'Many Rust drivers fit', 'Not part of it', 'Yes, in a public registry', 'Yes, many come with it', 'Yes, a very large choice'],
    score: [0, 1, 1, 0, 2, 2, 2],
  },
];

/** What happens when something breaks. */
export const trouble: Row[] = [
  {
    what: 'Does it catch my mistakes early?',
    why: 'A mistake found on your computer costs a minute. The same mistake in a finished device costs a visit.',
    cells: ['Yes: many memory mistakes, wrong pins, and code that would freeze the device', 'Yes: many memory mistakes', 'Yes: many memory mistakes', 'Few. C leaves most of it to you', 'Few. C leaves most of it to you', 'Some: the board description is checked, C leaves the rest to you', 'Few. C++ leaves most of it to you'],
    score: [2, 1, 1, 0, 0, 1, 0],
  },
  {
    what: 'After a crash, can I find out why?',
    why: 'The device is at a customer, and restarted at night. What happened?',
    cells: ['Yes, it keeps a record: which part failed, and why', 'It prints the error. Nothing found about keeping it', 'Not found in its pages', 'Some checks. Keeping a record is up to you', 'Yes, it can keep a full picture of the memory', 'Yes, it can keep a full picture of the memory', 'On the ESP32, it keeps a full picture of the memory'],
    score: [2, 1, null, 0, 2, 2, 2],
  },
  {
    what: 'If a part hangs, does it recover?',
    why: 'One piece of the program stands still. The device should notice, and restart by itself.',
    cells: ['Yes, and it notes which part hung', 'Not found in its pages', 'Partly: your code uses the timer of the chip', 'Not part of it', 'Yes, a setting', 'Yes, you turn it on', 'On the ESP32, you turn it on'],
    score: [2, null, 1, 0, 2, 2, 2],
  },
  {
    what: 'Can I update it without a cable?',
    why: 'Once a device hangs on a wall, nobody wants to plug it in.',
    cells: ['Not yet, only by cable', 'In development', 'Partly: you fetch the update, it installs it', 'Partly: with an added library', 'Yes', 'Yes', 'Yes, on the ESP32'],
    score: [0, 0, 1, 1, 2, 2, 2],
  },
  {
    what: 'If an update is bad, does the old version return?',
    why: 'A new version that does not start should not leave you with a dead device.',
    cells: ['Yes, by itself', 'On some chips', 'Yes, by itself', 'Not part of it', 'Yes, by itself', 'Yes, by itself', 'On the ESP32, if you add a check'],
    score: [2, 1, 2, 0, 2, 2, 1],
  },
  {
    what: 'Does it refuse updates from strangers?',
    why: 'Each update carries your digital signature. The device takes only those that are signed by you.',
    cells: ['Yes', 'Not found in its pages', 'Yes, a setting', 'Not part of it', 'Yes, a setting', 'Yes', 'On the ESP32, a setting'],
    score: [2, null, 2, 0, 2, 2, 2],
  },
];

/** What matters before somebody builds on it. */
export const choosing: Row[] = [
  {
    what: 'Can I build a product on it today?',
    why: 'A finished, numbered version is a fixed point that you can rely on.',
    cells: ['Not yet, there is no release', 'Early: version 0.6.0', 'Early: parts are at version 0.x', 'Yes: version 11.3.3', 'Yes: version 6.1.1', 'Yes: version 4.5.1', 'Yes: version 4.0.0 for the ESP32'],
    score: [0, 1, 1, 2, 2, 2, 2],
  },
  {
    what: 'How long is a version looked after?',
    why: 'Devices stay in use for years, and need corrections for as long.',
    cells: ['No promise yet', 'Not found in its pages', 'Not found in its pages', 'Two years', '30 months', 'Years: version 3.7 until July 2029', 'Not found in its pages'],
    score: [0, null, null, 2, 2, 2, null],
  },
  {
    what: 'Which language do I write in?',
    why: 'Rust finds many mistakes for you. C and C++ have more examples, and more people who know them.',
    cells: ['Rust', 'Rust', 'Rust', 'C', 'C', 'C. Programs also in C++ or Rust', 'C++'],
    score: null,
  },
  {
    what: 'May I use it in a product that I sell?',
    why: 'All are open source. Read the terms before you sell something.',
    cells: ['Yes. MPL-2.0: if you change Auris itself, you share those changes', 'Yes. MIT or Apache-2.0', 'Yes. MIT or Apache-2.0', 'Yes. MIT', 'Yes. Apache-2.0', 'Yes. Apache-2.0', 'Yes, with conditions. LGPL-2.1 for the core'],
    score: null,
  },
];

export const groups = [
  { title: 'What it can do', text: 'Your device on a normal day', rows: device },
  { title: 'When something goes wrong', text: 'Mistakes, crashes and updates', rows: trouble },
  { title: 'Before you choose', text: 'Versions, support, language and terms', rows: choosing },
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
