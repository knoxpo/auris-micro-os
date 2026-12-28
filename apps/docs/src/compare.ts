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
      'Auris uses parts of Embassy itself: its Bluetooth example runs on the Embassy executor',
    ],
    them: 'your program mostly waits for things, and async Rust suits you.',
    us: 'you want threads with priorities, and code that simply blocks.',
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

/** Auris first, then the others in the order of `systems`. */
type Row = [what: string, auris: string, ...others: string[]];

export const kernel: Row[] = [
  ['Language', 'Rust', 'Rust', 'Rust', 'C', 'C', 'C. Programs also in C++ or Rust', 'C++'],
  ['What runs', 'Threads. Async tasks only in examples', 'Threads and async tasks', 'Async tasks', 'Tasks, which are threads', 'Tasks of FreeRTOS', 'Threads', 'One loop. On the ESP32, in a FreeRTOS task'],
  ['Urgent work interrupts the rest', 'Yes', 'Yes', 'Between executors, not within one', 'Yes, a setting', 'Yes', 'Yes, unless a thread is cooperative', 'In the plain loop, only interrupt handlers'],
  ['Equal priority', 'Turns of 10 ms', 'Runs until it waits', 'Runs until it awaits', 'Turns, a setting', 'Turns', 'Turns, a setting', 'Does not apply'],
  ['Mutex with priority inheritance', 'Yes', 'Yes', 'Not found in its pages', 'Yes', 'Yes', 'Yes', 'Not in the language'],
  ['Periodic tick', 'None', 'None', 'None while nothing runs', 'Yes. Can pause when idle', 'Yes, on each core', 'Not needed', 'Not found in its pages'],
  ['Memory of the kernel', 'Never allocates', 'Stacks fixed by the build', 'Fixed by the build', 'Fixed or from a heap', 'Fixed or from a heap', 'Fixed or from a heap', 'Not found in its pages'],
  ['Second core', 'Not used', 'On RP2040 and RP235x', 'On RP2040 and RP23xx, and on the ESP32 by esp-rtos', 'Yes', 'Yes', 'Yes', 'On the ESP32, from ESP-IDF'],
  ['Waiting in an interrupt handler', 'Does not compile', 'A mutex panics', 'Only async code can await', 'Separate functions for handlers', 'Separate functions for handlers', 'Only calls that do not wait', 'Not found in its pages'],
];

export const ecosystem: Row[] = [
  ['Hardware', 'One chip, the ESP32', 'Cortex-M, RISC-V, Xtensa', 'STM32, nRF, RP2040 and more', 'Over 40 architectures', "Espressif's chips", 'Over 1,200 boards', 'Its own boards, and others through added cores'],
  ['The original ESP32', 'Yes, from revision 3.0', 'Yes', 'Through esp-hal', 'Through ESP-IDF', 'Yes', 'Yes', 'Yes'],
  ['Bluetooth', 'In an example only', 'LE, by board', 'LE, through TrouBLE and others', 'Not part of it', 'LE and Classic', 'LE and Mesh', 'On the ESP32, LE and Classic'],
  ['Wi-Fi and network', 'Planned', 'Wi-Fi and Ethernet, by board', 'Network stack, and drivers for some chips', 'TCP/IP library', 'Wi-Fi and Ethernet', 'Wi-Fi, Ethernet, Thread and more', 'On the ESP32, Wi-Fi and Ethernet'],
  ['Updates', 'Two slots, one trial, way back. By cable, not signed', 'Way back, on some chips. By network in development', 'Trial and way back. Signatures optional', 'Not part of the kernel', 'By network, way back, signatures', 'Through MCUboot, signed', 'On the ESP32, by network'],
  ['Tools', 'auris', 'laze, on top of cargo', 'cargo and probe-rs', 'Your own build, or CMake', 'idf.py', 'west', 'Arduino IDE or arduino-cli'],
  ['Newest version', 'No normal release yet', '0.6.0, October 2026', 'Executor 0.10.0', '11.3.3, October 2026', '6.1.1, November 2026', '4.5.1, December 2026', 'ESP32 core 4.0.0, November 2026'],
  ['Long-term support', 'None', 'Not found in its pages', 'Not found in its pages', 'Two years', '30 months for each version', 'Yes, 3.7 until July 2029', 'Not found in its pages'],
  ['Licence', 'MIT or Apache-2.0', 'MIT or Apache-2.0', 'MIT or Apache-2.0', 'MIT', 'Apache-2.0', 'Apache-2.0', 'LGPL-2.1 for the core'],
];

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
