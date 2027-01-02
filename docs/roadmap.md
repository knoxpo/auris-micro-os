# Roadmap

Every planned phase of Auris Micro OS, as a checklist. Phases and item numbers come from
sections 16 to 18 of the PRD v0.2. Items numbered C and O are the work packages of two newer
plans, Auris Connect v0.2 and Auris OTA v0.1. Where those differ from the PRD, the PRD's
decisions stay: our own bootloader, only the radio driver from Espressif, and at most 704 KiB.

## Where we are now

*Updated 1 January 2027.*

| Phase | Items done | State |
|---|---|---|
| M0 Facts | 6 of 6 | Done |
| M1 Kernel | 8 of 8 | Works on the ESP32 with only our own code. Three points to leave the phase: K-02 is partly done |
| M2 Radio contract | 6 of 6 | Done, and in `main`. An iPhone paired with the ESP32, and stayed connected for an hour. The `auris` package has no Bluetooth yet |
| M3 Boards and SDK | 7 of 11 | The `auris` package and `hello`. Every build reports its size, memory and contents. Board files are checked, and become a module for the program, which works on the ESP32. `auris new`, `build`, `flash` and `monitor` take a project to a running board, and `auris doctor` checks the computer |
| M4 Auris OTA core | 9 of 13 | The flash driver, the supervisor, the update, the settings store, diagnostics, the tests of power cuts, and recovery with U-04 are done. The signature check, and O0 to O2 with O5 are partly done. All of it is in `main`. Signed updates over the cable work on the ESP32, also after 13 real power cuts. Signed start works on the ESP32, and secure boot needs a second board |
| M5 Packages and power | 10 of 19 | `auris build` checks what a package says about itself, and drivers can be in C, which works on the ESP32. A shell on the device works on the ESP32, also in a release, where each command is signed. It can show the pins of the board file. Files are still missing there, and settings work partly. The power service is partly done. UART, SPI, PWM, pulse capture and 1-Wire are done. They pass their tests on the ESP32, alone and all at once, with I2C beside them, but no real device was ever connected. Deep sleep, light sleep, schedules and the time of day work on the ESP32. A press of the BOOT button woke it from light sleep, tried once. Nobody has measured the current there |
| M6 to M10 | none | Not started |
| AR Application runtime | 3 of 17 | The tree of names, AR-14 to AR-17, comes first. It shows the system, the threads and the files in the shell, in the emulator and on the ESP32. The devices are still missing in it. The rest comes after M7 and before v0.1 |
| MP Micro Plus and Edge, AE Application ecosystem | none | Not started. After v0.1 |
| Nano and Lite | 5 of 6 | Both run on the ESP32, with settings in both, and signed updates over the cable in Lite. The decision about a preview is open |

**Next: M4**, updates over serial. The 24-hour run of K-02 and the real parts of H-01 come later.

An item is ticked only when its "done when" was met by a test that was seen to pass. The tick
is set in the same commit as the work.

### Branches for the open items

A branch is created when its work starts. How branches work is described in
[branches.md](branches.md).

| Item | Branch | Merges into |
|---|---|---|
| K-02 Emulator and 24-hour run | `feature/long-tests`, merged. The result of the long run is still to come | `phase/1-kernel`, in `main` |
| M5 Several versions of the tools | `feature/toolchains` | `phase/5-packages-and-power` |
| M5 UART, SPI, PWM, pulse capture and 1-Wire | `feature/io-drivers`, and the repairs after the first run on the ESP32 in `feature/io-repaired` | `phase/5-packages-and-power` |
| M3 I2C and ADC drivers, test bench drivers, H-01 | `feature/bench-devices`, merged. The tests with real parts are still to come | `phase/3-boards-and-sdk`, in `main` |

## M0 Facts

- [x] **0.1 Read the board.**
  Done when: chip revision, flash size and module marking are recorded, and revision 3.0 or newer is confirmed.
  Proof: ESP32-WROOM-32, revision 3.1, 4 MB, in the [target file](../targets/esp32-wroom-32.toml) and the [board file](../boards/esp32-devkit-v1/board.toml).
- [x] **0.2 Workspace and versions.**
  Done when: one command installs the pinned toolchain, and builds run for host, ESP32 and RISC-V.
  Proof: [the setup test](https://github.com/knoxpo/auris-micro-os/actions/runs/52058916533) of commit 9e42a16 on a temporary Apple silicon Mac from GitHub, with macOS 26.7.3 and its own Rust and Homebrew hidden. `scripts/setup.sh` installed everything in 2 minutes, `scripts/check.sh` built and tested all three in 2 more, and a second `scripts/setup.sh` ended without an error.
  Only Apple silicon Macs. Espressif makes this compiler for Linux and Windows too, but not for Intel Macs, and `scripts/setup.sh` itself still needs an Apple silicon Mac.
  Since then, `scripts/setup.sh` leaves everything for the ESP32 to `auris setup`, with the same versions and checksums, for Linux and Windows too. [The setup test](https://github.com/knoxpo/auris-micro-os/actions/runs/52092342563) of commit c8639ea passed with that on temporary Macs with macOS 26 and 15.
- [x] **0.3 Bare start.**
  Done when: our own start-up code, with no Espressif package linked, prints the revision and reset reason, and the memory map is compared with the PRD.
  Proof on the ESP32: `bare-start` prints revision 3.1 and the reset reason, tests its memory and confirms itself, and its `fail-trial` build is rolled back. `start-test` passes. `scripts/own_code.sh`, part of `scripts/check.sh`, finds no Espressif package.
  The sizes in the PRD hold. [Every difference](esp32-memory.md) is written down.
  All ESP32 programs use this code now, see 1.0. `start-test` also shows that an overflow of the main stack is reported.
- [x] **0.4 Own bootloader and slots.**
  Done when: with no Espressif package linked, it starts a good image from either slot, refuses a damaged one, and goes back when a new one is not confirmed. Images are loaded over serial.
  Proof on the ESP32: good images confirmed from slot A and slot B, an image with one flipped bit refused, and a hanging update rolled back.
- [x] **0.5 Radio size test.**
  Done when: the size and memory of Espressif's Bluetooth example, with pairing on, are reported at `s` and `z`. Throwaway code.
  Proof: 455.6 KiB at `s` and 462.4 KiB at `z`, started and advertising on the ESP32, in [the result](../benchmarks/radio-size-a2a81739bc1e.txt). An iPhone connected to it later, in 2.0.
- [x] **0.6 Go or no-go.**
  Done when: one page gives the numbers and the decision. Up to 504 KiB: go. Up to 568 KiB: go, with a plan for the difference. Above that: stop.
  Proof: decided as go, in [go-or-no-go.md](go-or-no-go.md).

## M1 Kernel

The board results below were first measured with `esp-hal` doing the start-up and interrupt entry.
All of them were repeated on 26 December 2026 with our own code from 1.0.

- [x] **1.0 Chip basics: clocks, timer, interrupt routing, serial, pins.**
  Done when: 240 MHz is confirmed against an outside clock, and a pin, a timer interrupt and serial input all work, with no Espressif package linked.
  Works, all in our own code and without an Espressif package: 240 MHz from the PLL, a microsecond timer with an alarm, handlers for interrupt levels 1 to 3 with a thread switch on the way out, serial input by interrupt, and pins.
  Proof on the ESP32: `chip-test`, with `scripts/chip_test.py` at the other end of the serial line. It fits 240 MHz within 40 ppm, compared with a Mac's clock three times for 120 seconds, in [the result](../benchmarks/esp32-clock-f99c0e156719.txt). The measured errors were -7.4, -2.5 and -7.2 ppm, each with an uncertainty of up to 35.2 ppm from the serial line. The Mac's clock is the outside clock, and its own error, which nobody has measured, comes on top. 22 breakages on purpose were each noticed.
  The kernel and all examples use this code. No package of the workspace is from Espressif, and `scripts/own_code.sh` checks that for `Cargo.lock` and for every ESP32 program. `auris build` refuses such packages in a project.
  Handlers in RAM, such as the one for serial input, go on while the kernel writes flash. `kernel-test` shows that. If the serial interrupt still comes too late, the bytes that the chip mixed up are dropped and the loss is reported.
  Only the comparison with the outside clock shows the real speed. The board alone cannot tell a wrong PLL setting from the right one.
  Not covered: a pin with something wired to it, pins 34 to 39, and the strapping pins.
- [x] **1.1 Port interface and first switch.**
  Done when: two threads alternate, and every register is intact after 1 million switches.
  Proof: `kernel-test` on the ESP32, on 29 December 2026: 1,019,999 switches from one interrupted thread to another, and every register came back. [The result](../benchmarks/kernel-test-switches-esp32.txt).
  Runs with a test from before commit `737a9ca` did not prove it. They have 26 or 28 checks on the board, and the corrected test has 29. They counted the interrupts that asked for a switch, and not the switches. The test passed in the emulator even when nothing gave way. It also did not look at 16 of the registers that a switch has to keep. Now the port counts real switches, and the test looks at all of these registers. From commit `596cbfc` on, it also fails if a single interrupt loses its switch. Before that, almost 2 of 100 could get lost. The emulator does not have three of these registers, so only the board shows those.
- [x] **1.2 Ready queue.**
  Done when: host tests cover priority order, turn-taking and removal.
  Proof: `crates/kernel/tests/kernel.rs`. Breaking the removal on purpose, in five ways, makes the tests fail each time.
- [x] **1.3 Clock and deadlines.**
  Done when: sleep and timeout tests pass, including a simulated counter wrap.
  Proof: host tests and `kernel-test` on the ESP32.
- [x] **1.4 Primitives.**
  Done when: each one has host concurrency tests and a hardware test, and priority inheritance is shown on a trace.
  Proof: host tests with threads competing on a simulated chip, and `kernel-test` on the ESP32. No tool has tried every possible order of events yet.
- [x] **1.5 Interrupts.**
  Done when: a blocking call from an interrupt does not compile, and nested interrupts are tested.
  Proof: a test that must fail to compile, and 1,000 nested interrupts on the ESP32.
- [x] **1.6 Guards and crash record.**
  Done when: overflow, panic and watchdog each leave a readable record.
  Proof: `crash-test` on the ESP32.
- [x] **1.7 Trace and benchmark.**
  Done when: the speed and memory targets are measured, and stored with build ID and settings.
  Proof: [benchmarks/](../benchmarks/). Measured does not mean met, see K-03.

To leave this phase, on one core:

- [ ] **K-02** All kernel tests pass on host, emulator and hardware, and a 24-hour stress run misses no wake-up. *Partly done.*
  Done: the kernel tests pass on the host and on the board. In Espressif's emulator, everything in
  `kernel-test`, `start-test` and `crash-test` passes except 11 tests that cannot work there and
  are skipped: it erases flash at once, counts instructions instead of time, has no working
  watchdog, and does not stop a stack that is too full or a jump into data. All 11 pass on the board.
  The emulator never raises an alarm whose time has passed before it is set, so a program could
  wait there for ever. Now the clock moves such an alarm by up to 2 µs, only in the emulator. The clock wrap
  runs there too since then. The chip raises such an alarm at once. Espressif's manual says so, and
  `chip-test` has shown it on the board for an alarm 5 µs in the past. `chip-test` and `kernel-test`
  now also set 60,000 alarms in the past, now and up to 15 µs ahead, while other interrupts come. This
  passes in the emulator, and fails there without the change. [The numbers](../benchmarks/clock-alarm-emulator.txt).
  Some deadlines more than about 292 years ahead also made the emulator interrupt without end. The clock now takes
  everything from 142 years on as never, and both tests check that. The chip itself takes an
  alarm more than 2^63 µs ahead as one in the past.
  Both tests pass on the board too: [none of 60,000 alarms and waits was lost](../benchmarks/power-cuts-and-clock-esp32.txt).
  `stress-test` found no fault on the board in 1,800 seconds, with 7.6 million waits. It notices ten faults made on purpose.
  With a kernel that now and then does not wake a waiter, on seven different paths, it failed each
  time, mostly at the first loss. It does not see a loss that the next wake-up repairs within a
  fraction of a millisecond.
  On 29 December 2026 faults were put into the kernel, its port and the test itself, one at a time. `kernel-test` passed with many of them, and was repaired. It had not noticed switches that never came after an interrupt, 16 registers that a switch did not put back, a recursive mutex that never got free, a semaphore without its limit, waiters of a semaphore in the wrong order, flash that was never erased, and a measurement of masked time that measured nothing. So its passes before commit `737a9ca` say less than they seemed to. The first repair still let through a kernel that lost one switch in 64. Since commit `596cbfc` one lost switch in a million is enough to fail. A check that is lost is now a failure too. Two faults still get past it, and the tests on the host notice both: turns of 10 ms that never end, and a mutex whose new holder does not get the priority of those who still wait. [The list](../benchmarks/kernel-test-switches-esp32.txt).
  Missing: the 24-hour run. In a clean checkout of `phase/1-kernel`, with the board connected and
  the Mac on power with its lid open: `scripts/stress.sh 86400`. The result goes to `benchmarks/`.
  Decided on 27 December 2026: 6 tests of `kernel-test` may be skipped in the
  emulator. They are the length of a flash window, waking right after one, the clock wrap, and the
  10 µs limits for threads, interrupts and switches. The clock wrap no longer needs that. Any other skip there needs a new decision.
- [x] **K-03** Speed and memory targets met.
  Proof on the ESP32, in [the result](../benchmarks/esp32-5b446970b735.txt), each for 99 of 100 samples: thread switch 4.0 µs (limit 5), interrupt to waiting thread 5.2 µs (limit 20). Kernel memory is 3.3 KiB (limit 4). The longest single switch of 10,000 took 6.1 µs. It is the very first one, whose code still comes from flash. All others stayed below 5 µs.
  A thread that gives up the processor itself now switches inside the call, without an interrupt. So a waiting thread has either called the kernel or was interrupted. `kernel-test` mixes both in every order, with interrupts of level 1 to 3 at any moment, and no register that it looked at changed in 1.5 million switches. These were always counted as real switches. Before commit `737a9ca` it did not look at 16 registers, for floating point and the multiplier. 19 breakages on purpose were each noticed.
  Not reached: the stretch target of 2 µs.
- [x] **K-04** The kernel builds for RISC-V with no change to portable code. Proof: `scripts/check.sh`.

## M2 Radio contract

This phase is also C0 of Auris Connect, the radio adapter.

Decided on 26 December 2026: we keep our own copy of Espressif's `esp-radio` and change it,
instead of writing a new thin driver as the PRD planned. Its calls to `esp-hal` are replaced with
our own hardware layer, so an Auris image still never holds `esp-hal`. `esp-phy`, which it needs
for the radio's analog part, is treated the same way. Both are published under MIT or Apache-2.0,
and the copy keeps their licence texts.

- [x] **2.0 Reference.** Done when: a phone sees, connects to and pairs with the image from 0.5, and the memory it uses during that is written down.
  Proof: an iPhone did all three on 27 December 2026. The heap reached 15,884 bytes, in [the result](../benchmarks/bluetooth-reference-iphone.txt).
- [x] **2.1 eFuse and random numbers.**
  Done when: the device address matches what espflash reports, and the driver says whether its noise source is on.
  Works: `efuse` and `random` in `ports/esp32/chip`. They read the address with its checksum, the Bluetooth fuse and the ADC calibration, and refuse random numbers unless the ADC's noise source or the radio is on. Host tests cover the decoding.
  Proof on the ESP32, at commit `cee4c15` by the times of the logs, which do not name it: `chip-test` printed the same factory address as `espflash board-info`. It also shows that the driver says "off" without a noise source and "ADC" with it, and that it refuses random numbers without one, also once somebody else takes the ADC.
  Not covered: no board test asks yet whether the driver says "radio" while the radio is on. Nothing here can tell real noise from numbers that only look random.
- [x] **2.2 Copy without `esp-hal`.**
  Done when: our copies of `esp-radio` and `esp-phy` build for Bluetooth on our own hardware layer and kernel, `scripts/own_code.sh` finds no `esp-hal`, and every other Espressif package that is left is listed with its reason.
  Proof: `ports/esp32/radio` builds for Bluetooth on our chip layer, runtime and kernel. `scripts/own_code.sh`, part of `scripts/check.sh`, finds no `esp-hal`, and refused it when it was added on purpose. Its [list](../ports/esp32/radio/ORIGIN.md) names what is left from Espressif, and what is not clear about the licences. [Sizes](../benchmarks/radio-start-374ca4e9c3f8.txt) next to those of 0.5.
  This item says only that it builds. What it does on the ESP32 is in 2.3.
- [x] **2.3 Radio start-up.**
  Done when: the library starts, calibration data is stored and reused, and each callback that the library calls for Bluetooth has a test on hardware. Callbacks that it never calls are listed.
  Works on the ESP32, at the same commit as in 2.1: `radio-start` ended with ok, in [the result](../benchmarks/radio-start-cee4c15a6961.txt). The controller ran after 226 ms, answered 10 commands, and heard 124 advertisements with its own advertising switched on. It reused calibration data that the start before had stored. The library called 33 of its 61 callbacks, and the 28 others are listed.
  With the newest kernel, at commit b8c55b3: `radio-start` passed again. After its stored calibration was erased, it measured a new one and started in 245 ms, and the next start reused that and took 223 ms. Also, `callback-test` passed at commit a599c13. It checks 55 of the 61 callbacks, and `radio-start` checks `patch_apply`. The [list](../ports/esp32/radio/CALLBACKS.md) has all 61, with the 28 that were never called.
  During a connection of an hour, and while pairing, the library called none that it had not called in its first second, in [the result](../benchmarks/bluetooth-hour-2bf284e.txt). In that test a Mac saw the advertisements and connected.
- [x] **2.4 Packet path.**
  Done when: the Bluetooth host resets the controller and reads its version.
  Built: `auris-async` runs Embassy's executor in a kernel thread, `auris-bluetooth` connects the TrouBLE host to the radio driver, and the `bluetooth` example prints the version. Flow control lets the controller send at most 8 packets of data that the host has not read. The host's random numbers come from `random::fill`.
  Tested on this computer and in the emulator: two of the real hosts connect, pair and exchange data through this code, without a radio. There, 100 packets for a host that reads nothing for a while all arrive in order, and never more than 8 wait.
  Proof on the ESP32, at commit b8c55b3: `async-test` ended with ok, and `bluetooth` reset the controller, read its version, Bluetooth 4.2, and started to advertise as Auris. So the closed controller accepts the flow control.
- [x] **2.5 First connection.**
  Done when: a phone sees the device, and one connection holds for 1 hour. Size and memory are compared with 0.5.
  Built: the `bluetooth` example, a device named Auris that a phone can pair with. It counts connection time, lost connections and memory. Keys are not stored, and anyone near can pair at any time, so it is only for this test.
  Size: 390.9 KiB, 64.7 KiB less than in 0.5, in [the comparison](../benchmarks/bluetooth-fa7c9ffdc383.txt).
  With a Mac in place of a phone, on 27 December 2026 at commit 2bf284e: it saw the device and paired, and a later connection, which did not pair, held for 3,600 seconds without a loss. The radio's heap reached 11,328 bytes and did not grow. [The result](../benchmarks/bluetooth-hour-2bf284e.txt).
  The image from 0.5 reached 15,884 bytes with an iPhone, in [its result](../benchmarks/bluetooth-reference-iphone.txt). The two programs differ, so that is a rough comparison.
  With an iPhone, on the same day at commit 227fd1c: it paired, and that connection held for 3,600 seconds without a loss, with 3,459 numbers sent. The heap again reached 11,328 bytes. [The result](../benchmarks/bluetooth-hour-iphone-227fd1c.txt). One attempt before it failed to pair and was ended after 53 seconds, and it is not known by which device.

## M3 to M10

The PRD does not split these phases into numbered items yet. That happens when a phase comes near.
The C and O items get their "done when" from their own plan at the same time. Where one covers
the same work as an item from the PRD, the two are joined then.

### M3 Boards and SDK

- [x] The `auris` package and the `hello` example.
  Done when: a project outside this repository runs threads and prints with this one package, without naming `esp-hal`, and a panic leaves a crash record.
  Proof on the ESP32: such a project printed every second, confirmed its trial, and went back to the last version after a panic and after a hang with all interrupts masked. Both left a record.
  Not covered: if only one thread hangs, the others go on, and the new version still confirms itself.
- [x] Decorators for main, threads and tasks. The [proposal](../proposals/decorators.md) is agreed, with the steps D1 to D4.
  Done when: the "done when" of all four steps is met, and the programs that use the decorators pass on the ESP32.
  Built: all four steps, `#[auris::main]` on a plain and on an async function, `#[auris::thread]`, and with the feature `async` of the `auris` package `#[auris::task]` and `run_tasks`. `hello`, `bench`, `buttons`, `onboard`, `supervisor-test`, `update-test`, `async-test` and `bluetooth` are written with them, and so is the project of `auris new`. `scripts/check.sh` shows that such a program is the same to the byte as one with that code written by hand, and compares the text and the place of the message for 38 mistakes. Without the feature `async`, `hello` is the same to the byte as before it. The documentation shows the decorators.
  In the emulator, `supervisor-test` passes except the hang that needs the hardware watchdog, `scripts/update_test.sh` passes in Micro, `async-test` passes, and `hello`, `bench`, `buttons` and `onboard` start and print.
  On the ESP32, at commit f720cfb: `supervisor-test` passes in all four profiles, `scripts/update_test.sh board` in Micro and both sizes of Lite, and `async-test` and `hello` in Micro. `scripts/recovery_test.sh board` passes in Micro and Nano with the project of `auris new`. `bench` and `buttons` start and print, with nothing connected. `bluetooth` starts to advertise and runs for a minute, but no phone looked for it. The other board tests pass in the same version, with [these results](../benchmarks/decorators-esp32.txt).
  On 31 December 2026 an iPhone connected to `bluetooth` as it is written now, [paired and got its numbers](../benchmarks/bluetooth-iphone-73a3a13.txt), and Zed suggested `main`, `thread` and `task`.
- [ ] I2C and ADC drivers. *Partly done.*
  Works on the host: whole I2C transfers on a simulated bus, with chunks, clock stretching, refused bytes, stuck lines and dropped transfers, and the ADC's calibration.
  In programs: the board module hands out buses and voltages, and devices in several threads can share a bus. The ADC driver and the noise source of the random numbers cannot use the ADC at the same time. `bus-test`, `board-test` and `chip-test` pass on the ESP32 with that, on 27 December 2026 at commit `df4adf9`. `chip-test` first found a mistake there: a refused second user of the ADC took it away from the first.
  Works on the ESP32, with nothing wired to it: the ADC, and I2C with a device that the same chip pretends, blocking, async, asleep, and with a clock that is held.
  Found on the ESP32: the controller reports a missing answer to the last byte before a pause only in the next step, at every speed that was traced. Its status bit for the last answer already says "answered" in that pause, so the driver does not use it. It tells a refused address from a refused byte by the step, and in a longer write by the bytes that are still waiting. All checks of `bus-test` pass with that.
  Missing: a real I2C device with its own pull-up resistors at 100 and 400 kHz, known voltages for the ADC, and pin 36 or 39 held high while the ADC starts. Also not explained yet: 10,000 Hz was measured as 10,101 to 10,178 in different runs.
- [x] Board file format and its checks
  Done when: the build reads the board and target files, and refuses a wrong one with its file, line and reason.
  Proof: `tools/board`, whose tests run in `scripts/check.sh`. `auris build` and plain Cargo refuse the same files. The [format](board-files.md) has a version, and its page lists what cannot be checked yet.
- [x] Generated board module
  Done when: a program names devices and not pins, and `board-test` passes on the ESP32.
  Proof on the ESP32: `board-test` passed on 27 December 2026, at commit `df4adf9`, with nothing wired to the pins. It covers the bus, the analog input and the drivers through the module. `auris::board!` makes the module, and a program outside this repository compiles with it.
  Not covered: anything that is really connected to the pins.
- [ ] Test bench drivers. *Partly done.*
  Works on the host, with simulated parts: buttons with bouncing, long presses and a button that is stuck at the start, lights that start off, the distance sensor VL53L0X, and a voltage behind two resistors with a calibration. A missing sensor, a stuck bus, a failure of any single transfer, a sensor that never finishes and an old result that stays are each an error within half a second, and the next call works. 47 breakages on purpose were each noticed, two of them only after better tests.
  In programs: `auris.toml` and the board file choose them by name, and the program gets a device to use, not a pin. `board-test` tests them with nothing connected, and passes on the ESP32. `bench` uses all of them. Without parts it names all seven as missing there, and goes on.
  Missing: `bench` with the real parts, a ruler beside the distance and a multimeter beside the voltage. What ST's own code sets up in the VL53L0X, and what it writes before each start, is left out, so its range and accuracy are not known, and only a real sensor can show whether it measures at all. Buttons look every 5 ms, and do not use the edge interrupt yet.
- [x] Build report
  Done when: `auris build` shows image size, each memory region with stacks and heap, the largest parts, what is in the image and why, and what is left out, as text and as stable JSON, and ends with exit code 4 when a budget is exceeded.
  Proof: `scripts/project_test.sh` fills the program to exactly 704 KiB, and the upper data RAM, the instruction RAM and the RTC memory to the last byte. That builds, and a little more is refused each time. The main data RAM goes to within 63 bytes, and the next step of 64 is refused. The [page](build-report.md) describes the JSON, and a test keeps its fields.
  Not covered: the bootloader's 48 KiB only have a test with numbers. If a memory region overflows, there is no report, only the message. Auris has no heap yet, so that number was seen only in a test with made-up data.
- [ ] Core commands. *Partly done.* The [plan](../proposals/cli-and-workspace.md) is agreed.
  Works: `auris new`, `build`, `flash`, `monitor` and `doctor`. `auris` alone shows a list, `new` asks for what is missing, and the Tab key completes. `scripts/check.sh` creates a project outside this repository, builds it, writes it to a stand-in for the board and tests the refusals. On the ESP32, such a project printed every second, data at 0x13000 stayed, an interrupted write was repaired by the next one, and `monitor` gave the same output as `scripts/listen.sh` in 20 starts each. `doctor --port` found the right chip, revision and flash size, and tests take away each thing that it checks.
  Works too: `auris monitor --screen`, a full screen that scrolls, searches, pauses, saves, and connects again by itself. Tests in pseudo terminals with a stand-in for the board cover it. On the ESP32, `flash --monitor --screen` wrote a program, showed it, restarted the board with a key, searched, paused, and saved with `--save`. Not tried there: the key that saves, and pulling out a real adapter.
  Works too, on this Mac only: `scripts/install.sh` and the npm launcher, with files that `scripts/release.py` built and a server on the same computer. See [installing](install.md).
  Works on Linux x64 and arm64 and on Windows x64, on [GitHub's computers](https://github.com/knoxpo/auris-micro-os/actions/runs/52092342563): `auris setup` with the real compiler, `new`, `build`, `doctor`, and the install scripts. On Linux, all tests of the command pass too.
  Works too, on this Mac only: `auris board check` and `board init`, `inspect pins` and `inspect memory`, and `explain`, for the codes of the checks and for why something is in a program. They need no board. `scripts/project_test.sh` compares them with the report of a real build.
  Works too, from this Mac only: `auris test` and `auris bench`, as [their proposal](../proposals/test-and-bench.md) says. `scripts/project_test.sh` runs them with real builds on a stand-in for the board, and the tests of `examples/tested` also pass in the emulator. On the ESP32, [that test and its measurement passed, and a failed check and a panic were reported](../benchmarks/test-and-bench-esp32.txt). See [auris test](../apps/docs/content/docs/cli/test.md).
  Works too: `auris inspect tasks` asks the running program for its threads, how deep their stacks went and, with the feature `task-times`, their processor time. `scripts/shell_test.sh emulator tasks` and `board tasks` passed, also with a signed release. `scripts/schedule_test.sh board` also passed, where a long light sleep counts to no thread. See [auris inspect tasks](../apps/docs/content/docs/cli/tasks.md).
  The [release workflow](https://github.com/knoxpo/auris-micro-os/actions/runs/52103146967) ran on `main` on 27 December 2026 without publishing, and all its jobs passed.
  Not tried: a board on Linux or Windows, `flash`, `monitor` and the questions on Windows.
  Missing: a normal release. 0.1.0-preview.1 and 0.1.0-preview.2 are on the [releases page](https://github.com/knoxpo/auris-micro-os/releases) since 1 January 2027, and the install script brought both to one Mac from there.
- [ ] **H-01** All bench devices work through the generated board module. *Partly done.*
  Written: the [board file](../examples/esp32/bench/boards/bench.toml), the `bench` example with the states of the pump bench that need no radio, and [the wiring](bench.md). It names what is missing and goes on with the rest. Its states have tests that ran on the host. On the ESP32 without parts, it names all seven devices as missing.
  Pump and valve are on GPIO19 and GPIO18, not on 25 and 26 as in the PRD, because those two belong to the second ADC.
  With what is on the board, without wiring: the `onboard` example is written for the BOOT button and the light at D2. On the ESP32 it [saw a short and a long press](../benchmarks/power-cuts-and-clock-esp32.txt).
  Missing: the real parts. Done when `bench` prints `bench: ok`, by the steps in [bench.md](bench.md#test-it).
- [x] **H-02** Every board check has one passing and one failing example.
  Proof: HW-001 to HW-009 and HW-101 to HW-103 in `tools/board/tests/checks`, run by `scripts/check.sh`.
- [x] **B-02** A buttons-only firmware contains no radio, ADC, update or battery code.
  Proof: `scripts/project_test.sh` builds the `buttons` example as a project. Its report finds none of the four, and every package and Auris file in it is on [a list](../scripts/buttons_only.py). With four stand-in packages for such code, the build and the list both refuse it. `auris build` makes [this check](build-report.md#optional-code) for every project.
  The ADC code of Auris is found too, in a project that has a voltage in its board file, the update code in one that asks for it, and the battery code in one with the power service. In a throwaway merge before M2 was done, the check also found the radio code, which is in `main` now. It goes by names, so new code needs a name that says what it is.

### M4 Auris OTA core, over serial

- [x] Own flash driver
  Works: the driver refuses unaligned offsets and lengths, and everything outside the chip, before it calls the ROM. `RegionFlash` limits it to one part of flash, such as the slot that is not running, reads back what it writes, and pauses after each sector so that less urgent threads run. The parts of flash in PRD 5.1 have names, and each profile has its own layout of them. A test shows that in none of the four layouts two parts overlap or one lies outside. Tests on the computer cover the limits, the reading back and the pauses, and `flash-test` passes in the emulator.
  `flash-test` passed on the ESP32 on 27 December 2026. Of 224 erases of 4 KiB, the longest took 23.8 ms and the typical one 20.1 ms. Writing 256 bytes took at most 0.6 ms.
  Still open: the same measurement on worn or warm flash, where an erase takes longer. Some builds of `flash-test` stood still in the emulator, which lost an alarm whose time had passed. That is repaired, see K-02.
- [ ] Signing. *Partly done.*
  Written: `auris-signature` checks an ECDSA P-256 signature, with the `p256` and `ecdsa` packages of RustCrypto. Its tests use the published examples of RFC 6979. It adds about 44 KB to `hello`, less in a program that also pairs over Bluetooth, because both use `p256`.
  `signature-test` passed on the ESP32 on 27 December 2026. One check takes 159 ms.
  In the update: `auris_ota::Keys` is a fixed list of key IDs and public keys. An unknown ID, a malformed key and a wrong signature are all refused. Only a program with `auris-ota` or `auris-signature` links this check. Pairing over Bluetooth also links `p256`.
  On the computer: `auris ota key` makes a pair of keys, and `auris ota sign` makes a release of a build. The same build and key give the same signature, as in RFC 6979. The private key is not encrypted, and only its owner can read it. On Windows, `ota key` stops with an error, because it cannot make such a file there yet.
  On the ESP32: a program takes releases that this command signed, and refuses one that was signed with another key.
  Missing: a key that is kept in hardware.
- [x] Update sequence
  Works on the host, in `crates/ota`: a manifest with exactly one encoding, all checks before the first erase, writing by parts of at most one sector, progress saved every 64 KiB, going on after a break, reading back, and selecting the slot. The running slot is first made the confirmed choice, so a new image never starts before it is selected, and then only on trial.
  The flash is limited: `Device::limit` can write only the other slot, the slot choice and the progress, and can only read the running slot. All tests of whole updates and power cuts use it. `crates/ota/tests/signed.rs` runs whole updates with the real signature check and cuts the power at every write and erase. The other tests use a stand-in for that check, because it is faster.
  On the ESP32: `ota-test`, which updates itself with a copy of its own image, signed with a test key, and restarts five times. One update stops in the middle and goes on, one confirms itself, and one does not and is rolled back. A panic on the way makes the test fail, which was tried in the emulator at three places. It passes on the ESP32, also after 14 hard resets at random moments, with [these times](../benchmarks/ota-test-esp32.txt).
  In Lite: the same tests run on the computer with both of its layouts, and `ota-test` passes on the ESP32 in both sizes, also after 12 resets in the middle of the test in each, with [these results](../benchmarks/lite-updates-esp32.txt). Nano has one slot, so there every update is refused before flash is read or written, and `ota-test` does not build.
  Over the cable: `auris ota install` sends a release to a program that runs, and `auris::update` takes it, beside the text that the program prints. [The messages and frames](../apps/docs/content/docs/ota/cable.md). Tests on the computer run the real command against the real service with simulated flash, with lost, damaged, doubled and cut frames, a break at every part, restarts, and a cable that goes away. `scripts/update_test.sh` runs the whole way with a real program, and passes in the emulator and on the ESP32, in Micro and in both sizes of Lite. On the ESP32, a KiB takes 111 ms, and updates also came through beside a program that prints without a pause and after floods of requests, with [these results](../benchmarks/phase-4-together-esp32.txt). A program that does not use it stays the same to the byte.
  The bootloader has a number, which a running program reads from flash. A manifest that needs a higher one is refused. `ota-test` checks this in the emulator and on the ESP32.
  The self-test within 60 seconds and the stored security epoch belong to it: `auris::update` raises the epoch only after the confirmation, `auris ota sign` reads it from the program, and a release below the stored one is refused, also by an old program that somebody writes over the cable. `trial-test` passes on the ESP32 with [these results](../benchmarks/device-health-and-recovery-esp32.txt). `crates/ota/tests/epoch.rs` cuts the power at every write and erase of both together. It stops accidents, and nobody who has the board in hand.
  With a supervisor, an update pauses often enough that no thread is late. `crates/ota-link/tests/supervised.rs` runs both together with simulated time.
  Everything together, an update over the cable to a program with a supervisor, passes on the ESP32 in Micro and both sizes of Lite, with [these results](../benchmarks/phase-4-together-esp32.txt).
  Real power cuts: a person pulled the cable during 6 updates, with `scripts/update_test.sh board cuts`. Each time a whole version ran, and the update could be brought to its end, with [these results](../benchmarks/power-cuts-and-clock-esp32.txt). None of these cuts came during the check and selection, which takes 0.2 s.
- [x] Storage
  Works on the host: `crates/storage`, a store for settings and pairing keys, in Micro in the 64 KiB from `0x1E0000`. [How it works](storage.md). Tests with a simulated flash cut the power at every write and erase of 200 random changes, also while the next start repairs what is left, and compare all values with a simple list. A run of 2,500 changes had 336,109 cuts and found no mix. It also covers the migration of settings after an update, point 10 of the power cuts. 27 breakages on purpose were each noticed, three of them only after better tests.
  `storage-test` passed on the ESP32 on 27 December 2026, with four starts. A change takes 0.6 ms on average over 2,000, and at most 132 ms when the store cleans up.
  In Lite and Nano: the cuts run on the computer in the place and size of each layout, and `storage-test` passes on the ESP32 in all of them. Nano has settings but no place for pairing keys.
  Only the security epoch uses the store.
  After 6 real power cuts during updates, two of them during a confirmation, [the settings were good](../benchmarks/power-cuts-and-clock-esp32.txt). Whether one of them met a write to the store is not known.
  File system, for other data: `crates/fs` has files, folders, copy and move, and the [format](storage-format.md) is written down. `auris-volume` reads images on a computer. Tested on a computer, with a simulated disk whose power is cut at every write and erase, and that wears out, fails for a moment and leaves bits that are not sure. A file that grows at each start can now fill the volume: 2 MiB took 403 starts with 5,000 bytes each, and 32 before. Its ESP32 build has 13,052 bytes of code, or 15,960 with volumes, the disks for RAM and flash, and the flash driver. 448 bytes of that are in instruction RAM. `scripts/check.sh` checks the limit of 16 KiB for all of it together. The deepest call needs 3,200 bytes of stack by calculation, without the ROM.
  Volumes: a volume is a part of a disk, and no call reaches outside of it. Micro has 2 MiB for them from `0x200000`, on boards with 4 MiB of flash. Lite and Nano have volumes in RAM only.
  `volume-test` passed on the ESP32 on 28 December 2026: the same code uses files in RAM and in flash, and each file was whole after 12 resets at random moments while it wrote. It passed in 8 runs one after the other, after a fault in the watchdog was fixed that had kept 2 of 4 runs from ending. In an earlier run, each file was also whole after resets by the reset line. Nothing outside of the volume had changed, by a checksum on the chip and one from the computer, with [these times](../benchmarks/volume-test-esp32.txt). In both sizes of Lite and in Nano it passed with RAM.
  In the `auris` package: a table `[storage.<name>]` in `auris.toml` makes a volume, and `auris::storage!` gives its files to the program, with the same code for RAM and flash. `auris build` keeps the places in `storage.lock`, and refuses volumes that overlap, do not fit or changed their size. The example `examples/esp32/files` passed in the emulator and [on the ESP32](../benchmarks/files-esp32.txt), where its files survived each restart. See [files](../apps/docs/content/docs/sdk/storage.md).
  Missing for files: cuts of the real power, encryption, and disks outside of the chip. A program that uses the crates directly can still make a disk over a part of the system.
- [x] Diagnostics
  Written: crash records with reason, thread, address, build ID, uptime and the most that stacks used. Micro keeps 16, Lite 4, Nano 2. `auris::crash_record` reads them in a program, and `auris inspect crashes` from the computer, with tests that use a stand-in for the board. The larger `crash-test` passes in the emulator in all four profiles, also with a panic right at the start and with damaged data of the kernel.
  `crash-test` and `supervisor-test` pass on the ESP32 in all four profiles, with [these results](../benchmarks/device-health-and-recovery-esp32.txt).
  The compact log is [agreed](../proposals/compact-log.md), and its first version is built: `auris::log::warn!("tank {} is at {} C", tank, degrees)` sends a number and the values, in the same frames as an update over the cable. The texts stay in `target/auris/log` on the computer, and `auris monitor` finds them by the build ID. A message that has no room is dropped and counted. `scripts/log_test.sh emulator` passes in Espressif's emulator in all four profiles, with [these numbers](../benchmarks/compact-log-emulator.txt). Of 17 rules that were broken on purpose, 16 were noticed. The last one was a frame that goes out in two pieces, so that other text can get into it. The emulator probably sends too fast to show that. A review then found seven mistakes, which are fixed. A changed text gives another build ID, messages from before the thread of the log ran arrive too, and the crash record is kept before the log is sent. The emulator sends too fast to show a panic while the send buffer is full. Only a test on the computer covers that.
  On the ESP32, `scripts/log_test.sh board` passes in Micro, with [these numbers](../benchmarks/log-and-update-points-esp32.txt). A message with two numbers takes 3.8 µs there, and `println!` 8.5 µs. The first run found that `auris monitor` threw away the first crash of a program that crashes right at its start, which is repaired.
  Not in the first version: messages kept in flash, the log over Bluetooth, and messages of the kernel and the drivers. The board run was in Micro only.
- [x] Supervisor
  Works: threads check in, a late one resets the device and leaves a record with its name, and the hardware watchdog resets if the supervisor itself no longer runs. A new version confirms itself only when its threads and its own checks are good, within 60 seconds. `crates/supervisor` has tests with a simulated clock. In the emulator, `supervisor-test` passes in all four profiles except the hang that needs the hardware watchdog, and `trial-test` in Micro and both sizes of Lite. In Nano, which has no trial, a program with a supervisor now has a watchdog after the start too.
  On the ESP32: both pass, `supervisor-test` in all four profiles and `trial-test` in the three with a trial, with [these results](../benchmarks/device-health-and-recovery-esp32.txt). The hardware watchdog ends a hang with all interrupts masked, and the next start stores a record of it.
- [x] Serial recovery in the bootloader
  Works: if no slot holds a whole program, and only then, the bootloader waits for `auris ota recover`, writes slot A, checks it and starts it. This is in all profiles, also in Nano with its one slot. The rules are in `crates/boot/src/recovery.rs`. Tests on the computer cut the power at every write and erase, take the cable away after every request, and damage requests and replies.
  Each start reads a slot at most once. With the largest programs, this has to end before the watchdog restarts the device after 9 seconds. On the ESP32 it takes 4.2 seconds in Micro, 2.7 and 1.2 in Lite, and 0.6 in Nano.
  It always writes slot A. If a sector there is worn out, recovery does not help.
  It checks the SHA-256, and a signature only with signed start, because without secure boot the ROM takes any program over the same cable.
  `recovery_test.sh board` passes on the ESP32 in all four profiles, also the restart by the watchdog, which the emulator does not have, with [these results](../benchmarks/device-health-and-recovery-esp32.txt). The real power was not cut during a recovery. It is ticked all the same, because U-04 asks only for two damaged slots, and the bootloader checks every slot anew at each start.
  `tools/cli/tests/layouts.rs` shows in each layout that recovery changes nothing outside slot A, and that all crash records stay readable. The bootloader has to stay below 32 KiB in all of them, and `scripts/check.sh` stops if it does not. With signed start, it may have up to 36 KiB in Micro and Lite.
- [x] Secure boot, the software part
  There are two layers, and [the plan](../proposals/secure-boot.md) compares them. Signed start [works on the ESP32](../benchmarks/signed-start-esp32.txt) in Micro, with `scripts/signed_start_board.sh`. Secure boot of the chip has not run on one. Not tried on the ESP32: updates and recovery with signed start on, and Lite and Nano.
  Signed start: a switch in our own bootloader, off by default. With `auris flash --signed-start on`, it starts only programs that are signed with the key of the project, in both slots, on trial, on the way back and in recovery. `--signed-start off` turns it off again. It changes no fuse. Whoever has the cable can still replace the bootloader. Without the option, the bootloader and every program stay the same to the byte.
  Secure boot of the chip: `auris-pack sign-bootloader` signs a bootloader for the ROM. No part of Auris can set a fuse of a chip.
  Tests on the computer: `crates/boot/tests/signed.rs`, `crates/ota/tests/signed_start.rs` with a power cut at every write and erase of a signed and an unsigned update, `tools/pack/tests/signing.rs` with real keys, and `tools/cli/tests/flash.rs`. In the emulator, in all four layouts: `scripts/signed_start_test.sh` for both layers, and `scripts/recovery_test.sh signed-start` for recovery. Updates exist only in Micro and Lite: `scripts/update_test.sh emulator signed-start` sends whole ones with `auris ota install`.
  Not covered by either layer: somebody who swaps or imitates the flash chip between the check and the start. That needs flash encryption, which is not planned for v0.1.
- [ ] Secure boot, the test on a chip. *Needs a second board.*
  It cannot be undone, so it does not happen on the board that all other tests need. [The steps](../proposals/secure-boot.md#the-test-on-a-second-board) are written down. The first of them, signed start without any fuse, needs no second board, and is done in Micro.
- [x] **U-04** Serial recovery works with both slots damaged
  `scripts/recovery_test.sh emulator` passes in Micro, both sizes of Lite and Nano: every slot holds a damaged program of the largest size, the serial line closes, the emulator is ended in the middle and started again, and then the new program runs. Nothing outside slot A has changed.
  `scripts/recovery_test.sh board` passes on the ESP32 in all four profiles, without the cut of the power.
- [ ] **U-05**, signed part: a signed start and a refused start are both shown on a chip. *Needs a second board.*
  With signed start, both are shown on the ESP32. The PRD asks for the spare board, so secure boot of the chip stays open.
- [x] Power cuts at points 1 to 11 of the update, over serial
  Works on the host: `crates/ota/tests/power_cut.rs` cuts the power at every write and erase, with four kinds of damage, and has a test for each of points 1 to 9 and 11. `crates/storage/tests/update.rs` has point 10, the settings. Both run in the layouts of Micro and of both sizes of Lite.
  On the ESP32 over serial, in Micro: `scripts/update_test.sh board resets` reset the board 35 times at random moments of the transfer, the finish, the selection, the wait for the restart and the trial. Each time a whole version started, and the update could go on or start again. The reset line stops the chip and not its power.
  With the real power, in Micro: [6 cuts](../benchmarks/power-cuts-and-clock-esp32.txt) in the transfer, the wait for the restart, the trial and the confirmation. All passed.
  Each point by itself: `scripts/update_test.sh points` stops a test build at each of the 11 points and resets it: before a write or an erase, in the middle of it, and while it is repeated or made slow. `scripts/update_test.sh pull` has a person cut the power there, 7 times. Of these, the cut at 5 meets the erase. The ones at 4 and 6 meet a write that is half done, or about one time in ten the erase that the test adds before it. The ones at 9, 10 and 11 meet a write that is half done, but seldom a bit that changes. The one at 3 meets no write. The stopping code is in no normal program, which `scripts/check.sh` looks at. Tests on the computer compare the points with whole updates. Both pass in the emulator, which tests the scripts and skips a reset in the middle of an erase, because an erase takes no time there. The [page](../apps/docs/content/docs/contributing/scripts.md#a-stop-at-each-of-the-11-points) says what such a stop can hide.
  On the ESP32, `scripts/update_test.sh board points` passes in Micro at all 11 points, and `pull` with the reset line in place of a person, with [these results](../benchmarks/log-and-update-points-esp32.txt). The flash chip kept its power, so these are no power cuts.
  With the real power at points 3, 4, 5, 6, 9, 10 and 11, in Micro: a person pulled the cable once at each, with `scripts/update_test.sh board pull`. [All 7 passed](../benchmarks/power-pulls-at-points-esp32.txt).
  Not shown: a cut in the middle of each real write, a cut in Lite, and more than one cut at each of these points. The 20 cuts at each point are U-02 in M7.
- [ ] **O0 to O2, O5** Signed release format, receive, resume, trial, confirm, roll back, and health and power checks. *Partly done.*
  Works on the computer, in the emulator and on the ESP32: the release file, receive, resume, trial, confirm and roll back, over the cable. A program can refuse an update while it is busy, has too little power or has an output on. It is asked before each part and before the restart, and both wait for it.
  With the power service of M5: the example `update-power` asks it. `scripts/update_test.sh emulator power` passes: on mains the update goes through, a made-up voltage that falls stops it in the middle and before the restart until there is enough again, and without a battery the device refuses before the first part and before the restart. `crates/ota-link/tests/power.rs` shows the same on the computer.
  On the ESP32, `scripts/update_test.sh board power` [passes](../benchmarks/log-and-update-points-esp32.txt) in Micro, with a made-up voltage and no battery.
  Missing: the same with a real battery, which comes with P-01.

### M5 Packages and power

- [x] Package metadata
  Done when: a package says in its `Cargo.toml` what it is and what it needs, the drivers of Auris do so, `auris build` refuses a package that does not fit the project with its file, line and reason, and each rule has an example that passes and one that does not.
  Proof: `tools/board/tests/packages.rs` has the rules. `scripts/project_test.sh` builds a project with such a package, and sees it refused three times before anything is compiled. The [page](packages.md) describes the format.
  The settings are those of the example in section 9.2 of the PRD. `profiles`, `uses`, `buffer_bytes`, `target` of a board, and the types `analog-input` and `i2c` were added to them.
  Not covered: what a driver says about its stack, buffers and heap is not compared with anything, and neither are `interrupt` and `exclusive`. Auris has no device interface yet, so that check was seen only with made-up packages. The checks for a missing bus or analog input were seen only with made-up targets. A board file cannot name the driver of another package yet.
- [ ] Marketplaces. *Partly done.*
  The [proposal](../proposals/marketplace.md) has the decisions. Built: `auris marketplace add`, `list` and `remove`, and `auris add`, `publish` and `build` with every added marketplace. `tools/cli/tests/marketplace.rs` has the tests of the commands, and `scripts/registry_test.sh` goes the whole way with a public, a private and the official one, all folders on one Mac and without a network.
  Missing: the official address answers with a valid certificate, `marketplace.toml` in the repository `auris-packages`, the first packages there, a marketplace on GitHub, and a second computer that uses one. The points below describe the single private registry that came before.
- [ ] Private registry. *Partly done.*
  The [proposal](../proposals/private-registry.md) has plain files in a private Git repository, with no server. The owner has decided the place, the address and the prefix of the names.
  Works on one Mac: `auris publish` puts a package into a checkout, and Cargo then finds, unpacks and builds it. `tools/cli/tests/publish.rs` has a test for each refusal, with a registry that it makes itself and without the network. A driver published this way was built once into an image for the ESP32, which was not run.
  Works there too: `auris add` shows every new package, where it comes from and which ones run code on the computer, before it changes the project or anything of them runs. It refuses a name of the registry from crates.io, and a package that does not fit the project. `tools/cli/tests/add.rs` has the tests.
  `auris build` refuses a package from crates.io that has a name of the registry, and with `build_scripts = "refuse"` in `auris.toml` every package that would run code on the computer in this build, except for the project itself and what Auris brings. A package from Git with such a name is refused if the project does not name its address. It does so before anything is compiled. `tools/cli/tests/sources.rs` has the tests.
  `scripts/registry_test.sh` goes the whole way with a registry of its own and no network: it publishes a driver, adds it, builds the project for the ESP32 and runs it in the emulator, where the driver measures with a simulated sensor. A yanked version still builds where it is locked, and a new project gets the older one. A changed package is refused, also if the index was changed with it.
  Not covered: `cargo build` and editors, which do not ask Auris. The image did not run on a board.
  The real registry has its settings and its setup page since 29 December 2026. The owner made its repository public that day, and GitHub blocks forced pushes to its main branch. So a package in it can be read by everybody.
  Ready for it later: `auris-bh1750` and `auris-veml7700` in [examples/packages](../examples/packages), drivers for light sensors that stand alone, each with its own version and `Cargo.lock`. They are not published yet. `auris-device` has to be published first. An earlier form of the BH1750 driver, without its class, went the whole way in a copy of the real registry on one Mac.
  Missing: a package in the real registry, and a second computer that uses it. Some decisions at the end of the proposal are open, such as who may publish.
- [x] C driver
  Done when: a package with C source of its own, a build script and a Rust adapter builds with `auris build` in a project outside this repository, and passes its tests on the computer and on the ESP32. Between C and Rust there are only fixed-width types, opaque handles, explicit sizes and status codes. The adapter gives the C code its bus and its delay. The metadata, the build report and the page of the package say that it contains C, which shares the memory of the firmware and can corrupt it.
  Works on the computer: `auris-sht3x`, a driver in C for a temperature and humidity sensor, with a simulated sensor. Every answer that a sensor can send, every damaged bit, each failed transfer, and each wrong pointer, length and size at the border has a test.
  In programs: `scripts/project_test.sh` builds a project with such a package outside this repository. The report names it and its C file, and no path of the computer is in the program. The C library, C code without the mark in the metadata, a missing C compiler, a header outside `src`, two packages with a C function of the same name, `_Thread_local` and constructors are each refused.
  In the emulator: `c-driver-test` passes, with two threads in the C code at once and one that comes in between about 600 times. A kernel that did not restore the chip's register for loops was noticed.
  On the ESP32: `c-driver-test` passes, with [these results](../benchmarks/phase-5-esp32.txt).
  Not covered: a real sensor. A [page](c-drivers.md) describes such packages. C++ is not built, and stays behind a wrapper in C.
- [ ] Power service. *Partly done.*
  Done when: `[services.power]` in `auris.toml` chooses battery or mains, and a wrong setting is refused with its line and reason. A program on a battery gets the voltage, never a percentage, and an answer whether there is enough power, by rules that are tested on the computer with made-up times and voltages. The same program builds for mains without ADC code. Drivers and services can hold wake locks with a name, and `auris inspect power` lists them. The [proposal](../proposals/power-service.md) has the details.
  Works on the computer: `crates/power` has the rules, and its tests make up the time and the voltage. `tools/board/tests/power.rs` has each setting that is accepted and each that is refused. The [page](power.md) describes the service.
  Works in the emulator: the `power` example prints `mains` and yes when it is built for mains. Built for a battery it says no, because the emulator has no ADC and so there is no voltage.
  Wake locks and `auris inspect power` came with light sleep, and work on the ESP32. Since 1 January 2027 the command also shows the last voltage of the battery, how old it is, and whether there is enough. The texts have tests on the computer. `scripts/shell_test.sh emulator power` passes in the emulator, which has no ADC, so it says there that there is no voltage. `scripts/shell_test.sh board power` passed on the ESP32 in Micro, with no battery connected.
  Missing: a real battery, see P-01, and a driver for a fuel gauge, so no program can show a percentage.
- [ ] Device shell. *Partly done.*
  The [proposal](../proposals/device-shell.md) describes commands on a running device, over the cable, with `auris shell` or any serial terminal. A release has it only by choice, and then with signed commands.
  Done, steps 1 and 2 of 7, in the emulator and [on the ESP32](../benchmarks/shell-esp32.txt): one reader takes the cable and tells frames from text. A program can have `help`, `version`, `uptime`, `threads`, `crashes`, `restart` and `priority`, with `auris shell` and in any serial terminal, alone or beside updates. `scripts/shell_test.sh emulator` drives both with the real `auris` command and passes in all four profiles, and `scripts/update_test.sh emulator shell` passes in Micro and both sizes of Lite. On a busy computer, it failed now and then. The emulator needs ten times as long as the ESP32 for a signature check, so `auris` asked again, and the device was still busy with that when the next command came. The test now waits until the device is ready. Without the feature `shell`, `hello` is the same to the byte as before.
  Done, step 3 of 7, in the emulator and [on the ESP32](../benchmarks/shell-joined-esp32.txt): a function with `#[auris::command]` is a command of the program. A program can have several apps, each with commands of its own, so two of them can both have a `level`. `auris shell --app` shows only one app. A command may take as long as it needs. The example is `examples/esp32/apps`. Each mistake in such a program has a tested message.
  Tests on the computer lose, damage, double and cut frames at every place, with text between them, also with the real `auris shell`, and each command runs once. Codes from the device that steer a terminal are dropped.
  Done, step 4 of 7, in the emulator and [on the ESP32](../benchmarks/shell-joined-esp32.txt): release builds. `auris build --release`, `auris flash --release` and `auris ota sign` make a release without a shell, or with one that runs only what the owner of a key has signed. `auris` asks once which of the two, and refuses every release with an open shell, also for signed start. The key is not the one for updates. Recorded, changed, repeated and foreign signatures run nothing, and neither does one made for an update. A signed command that somebody keeps away from the device can still run for a minute at most, and not after `auris shell` has ended its session. The build report names the kind of the shell. No outside expert has reviewed the code for signing in.
  On the ESP32, `scripts/shell_test.sh board` and `scripts/update_test.sh board shell` pass in Micro without a person. The random numbers for a session get along there with a program that reads the ADC all the time. `scripts/shell_test.sh board` also [passes with the new drivers merged](../benchmarks/phase-5-together-esp32.txt), but no program has used the shell and those drivers at once.
  Done, step 5 of 7, in the emulator and on the ESP32: a program with a board file can list `board::pins`, which shows each pin by its name, how it is set up and its level. It changes none, and a program without it is the same to the byte. `scripts/shell_test.sh` tries it with every pin of its board file. The emulator has no registers of the pins, so only the board shows how they are set up. Nothing was connected to them.
  On 2 January 2027, `scripts/shell_test.sh board` passed on the ESP32 in all four profiles, and `scripts/update_test.sh board shell` in Lite with 1 MB, with [these results](../benchmarks/shell-all-profiles-esp32.txt).
  Missing: `scripts/update_test.sh board shell` in Lite with 512 KB. Nobody has seen the outputs go off before `restart`. `auris shell` on Windows and Linux only compiles.
  Done, step 6 of 7, settings, in the emulator and [on the ESP32](../benchmarks/shell-all-profiles-esp32.txt): `auris::settings!` gives a program values with a name, a type and a default, and the shell lists, reads, sets and removes them. A value of the wrong type or length is refused, and the old one stays. The program, the shell and the update share one owner of the store, and a test on the computer cuts the power at every write and erase of that. No command reaches a pairing key or a setting of the system. To test again: `scripts/shell_test.sh emulator settings`. On the ESP32 it passed in all four profiles, and beside updates in those that take them. An earlier run there failed with `TooManyKeys`, because another test had left two keys of the system in flash, and there is room for two.
  Done, step 7 of 7, files, in the emulator and [on the ESP32](../benchmarks/files-esp32.txt): a program can list `ls`, `cat`, `write`, `cp`, `mv`, `rm`, `mkdir` and `space`. `scripts/shell_test.sh emulator files` tries each of them on a volume in RAM and on one in flash, with a full volume, missing files, names that are too long and paths outside of the volumes. Nothing is left half written, and in the emulator no other byte of flash changes.
- [x] UART driver
  Done when: a program sends and receives with a deadline on UART1 and UART2, through the board file and the traits of `embedded-io`. On the ESP32, with TX read back inside the chip, every byte value arrives at 300 to 921,600 baud with each parity, no byte is lost at 115,200 baud while flash is written, and lost or damaged bytes are reported.
  Works on the ESP32 with nothing connected: `uart-test` joins the two ports inside the chip, and passed three times in a row, 69 of 69 checks each, with [these results](../benchmarks/serial-lines-esp32.txt). Its first run had failed. The driver had read the two addresses of the sender the wrong way round, and a port that was dropped while it was sending left old bytes for the next user. The [proposal](../proposals/io-drivers.md#what-the-esp32-showed-about-uart) has the measurements. Tests on the computer cover the registers, every error and the board file. In Espressif's emulator, with the ports joined outside of it, bytes went through in both directions and in a flash window. The emulator knows no speed, no parity and no pins, so most checks of `uart-test` fail there, and this proves little.
  After the drivers were joined, it passed twice more, with [these results](../benchmarks/io-drivers-esp32.txt).
  It also lost no byte [beside the radio](../benchmarks/io-drivers-esp32.txt). Not covered: a real device, a long wire, and another clock at the other end. To test again: `scripts/run.sh uart-test 120 "uart tests done"`
- [x] SPI driver
  Done when: devices in two threads share SPI2 or SPI3 through `SpiDevice` of `embedded-hal`. On the ESP32, with MOSI read back inside the chip, transfers of 0 to 1000 bytes are right in all four modes at 100 kHz and 10 MHz, a long one lets other threads run, and only one chip select is ever low.
  The [proposal](../proposals/io-drivers.md) has the details. Built: the driver, the board file and `spi-test`, which needs no wires and passes on the ESP32, five times in a row, in [this result](../benchmarks/spi-esp32.txt). The first run failed one check. The check was wrong, and the driver was also slower than it had to be. A transfer of 1000 bytes takes 0.4 % of the processor at 100 kHz and 27 % at 10 MHz. Tests on the computer read every edge of a simulated bus as a device would, in all modes, and cover each error.
  After the drivers were joined, it passed twice more, with [these results](../benchmarks/io-drivers-esp32.txt).
  It was also right [beside the radio](../benchmarks/io-drivers-esp32.txt). Not covered: a real device. At 10 MHz only our own input read the bytes back, because no thread can watch the pins so fast. The emulator has no SPI2 or SPI3 that moves bytes, so it shows nothing here. The test on the ESP32, with nothing connected: `scripts/run.sh spi-test 30 "spi tests done"`
- [x] PWM driver
  Done when: a program sets the duty of up to eight outputs through `SetDutyCycle` of `embedded-hal`. On the ESP32, the pulse capture measures the right period and duty from 50 Hz to 40 kHz, nothing and full are steady levels, and the output is off at the start, after a drop and after a panic.
  The [proposal](../proposals/io-drivers.md) has the details. Built. `pulse-test` passes on the ESP32 with nothing connected: period and duty at 50 Hz, 1 kHz, 25 kHz and 40 kHz, nothing and full, and off at the start, after a drop and after a panic. The first run there showed that a duty right after another one was lost. That is repaired, and the last one counts. Eight outputs at once, on four timers with a frequency each and four of them active low, were right in 24 of 24 measurements. Tests with simulated registers check every frequency and every duty.
  `panic-test` makes real panics and an exception with eight outputs on, and the coprocessor of the chip watches the pins: each output was off within 46 us, and pins 4 and 12 to 15 stayed off through the restart. The [proposal](../proposals/io-drivers.md#pwm) says which pins have nothing but a resistor to hold them meanwhile. Not covered: a real device, such as a fan or a servo, and an oscilloscope. To test again, with nothing connected: `scripts/run.sh pulse-test 60 "pulse tests done"` and `scripts/run.sh panic-test 40 "panic tests done"`
- [x] Pulse capture driver
  Done when: a thread sleeps until a signal has ended, and gets how long each level lasted. On the ESP32, lengths from 10 us to 98 ms are right to one step, also while the radio or another thread is busy, and a signal that is missing, too long or endless is an error.
  The [proposal](../proposals/io-drivers.md) has the details. Built. `pulse-test` passes on the ESP32 with nothing connected: lengths from 10 us to 98 ms are right to one step and 0.3 us, compared with the cycle counter of the processor, and a missing, too long or endless signal is an error. The first runs there showed four faults, which the proposal lists. A review found a fifth: a level that was a little too long could look like a pulse of less than 1 us, while the other input was read. All are repaired, and tests with a simulated RMT that behaves as the chip did cover them.
  The test thread sleeps while another one makes the signal. Beside the radio, `radio-io-test` measured repeating pulses of 10, 30, 2000 and 98,000 us that PWM made, all within one step. It used `measure` there, and not `capture`. Not covered: a real device. To test again, with nothing connected: `scripts/run.sh pulse-test 60 "pulse tests done"` and `scripts/run.sh radio-io-test 480 "radio io tests done"`
- [x] 1-Wire driver
  Done when: reset, bytes, checksum and the search for addresses work on two buses, and the thread sleeps meanwhile. On the ESP32, a pretended device on the same pin answers, and a missing device and a shorted line are errors.
  The [proposal](../proposals/io-drivers.md) has the details. Built. `pulse-test` passes on the ESP32 with three pretended sensors on the pin: every byte, the search, a missing device and a shorted line. Tests with a simulated bus check the search with many addresses, and each error. The first driver on it is for the temperature sensor DS18B20, and it reads the pretended sensors.
  A review found that two threads with a bus each disturbed each other, because of the order of the channels. That is repaired, and `io-test` now has a thread for each bus. `pulse-test` also starts one bus just when the other ends.
  `pulse-test` now runs all of it on each of the two buses, with the checksums of addresses and answers, and finds that another thread gets 95 % of the processor while a bus works. Not covered: a real sensor, a long line, and a search beside other drivers. To test again, with nothing connected: `scripts/run.sh pulse-test 60 "pulse tests done"`
- [x] All peripherals at once
  Done when: UART1, UART2, SPI2, SPI3, PWM, pulse capture, 1-Wire and I2C work at the same time in one program on the ESP32 without a wrong byte or length. A reset of one block disturbs no other, a second user of a block is refused, and no stack has less than 256 bytes left.
  Built: `io-test`, with seven threads, of which each 1-Wire bus has one. Before 29 December 2026 the two 1-Wire buses only took turns there, and with two threads the test found a fault, which is repaired. It passes on the ESP32 with nothing connected, with [these results](../benchmarks/io-drivers-esp32.txt). No round was wrong in any part. Five resets of SPI2 and more than 1600 starts and ends of UART1 disturbed nobody. A second user of UART1, UART2, SPI2, SPI3, PWM and the RMT was refused each time. Each stack has at least 672 bytes left. Tests on the computer check that each block changes only its own clock and reset. In the emulator a second user was refused each time, and nearly everything else fails there, because it lacks this hardware. The [cost of each driver](../proposals/io-drivers.md#what-each-driver-costs) in flash, RAM and stack was measured from built programs. `hello` and `buttons` are the same to the byte as before. It [passed once more](../benchmarks/phase-5-together-esp32.txt) after the device shell was merged.
  Since 30 December 2026, bytes of data go over I2C in it, to a device that the chip pretends at 10 kHz, and a second user of the I2C controller gets an error from the driver. That needed two repairs: a read of the I2C FIFO could take out two bytes, and a second bus on a controller panicked. Not covered: a real device, and I2C at a higher speed beside the others. Beside the radio, no byte was wrong, but [it is open](../proposals/io-drivers.md#beside-the-radio) if the radio hears less then. Of the resets, only those of SPI2 and UART1 are made on the chip. To test again, with nothing connected: `scripts/run.sh io-test 120 "io tests done"`
  The board file's side has its own test, which changed with these drivers: `scripts/run.sh board-test 20 "board tests done"`
- [ ] Several versions of the tools side by side. *Partly done.*
  Done when: `auris setup` never replaces a compiler that is there, a project names its version, and one computer can choose another. Two compilers that really differ build two projects on one computer, and the setup test passes on Linux and Windows.
  The [proposal](../proposals/toolchains.md) has three steps, and its eight decisions were agreed on 30 December 2026. Step 1 is built: a folder and a name in rustup for each version, `auris tools list`, `use` and `remove`, and the version in each build and its report. `scripts/toolchains_test.sh` shows it on one Mac with the real rustup and copies of the compiler: every file of another toolchain `esp` stays as it was, and `hello` is the same image, byte for byte, as with the compiler under its old name.
  Step 2 is built, and tried with the real files on one Mac with Apple silicon: `auris setup` downloads the compiler itself, without `espup`, and compares each archive with a checksum. The tests have archives made from a compiler that was there, and `hello` is the same image with the result. Files with another checksum are refused, and leave nothing. On 2 January 2027, Rust and the compiler were taken off that Mac, and `scripts/setup.sh` installed them again in 181 s. The bootloader and four examples are the same images, byte for byte, as with the compiler from `espup`.
  Missing: two compilers that really differ, Linux and Windows, and step 3. To test again, without a board: `scripts/toolchains_test.sh`
- [ ] Sleep, schedules and the time of day. *Partly done.*
  Done when: on the ESP32, a program sleeps light or deep and wakes by time and by a button, and learns why. It goes off and comes on at set times, and sleeps after a time without use. All of it is set in `auris.toml` and the board file, and a wrong setting is refused with its file, line and reason. A wake lock with a name keeps the device awake, and `auris inspect power` shows it. A connection that the device trusts sets the time of day by itself, the cable first. A version on trial does not go back because of sleep, and a program without sleep is the same to the byte.
  The [proposal](../proposals/sleep.md) starts with four devices and their files, and has the steps. The first version comes without Bluetooth. Phase 6 adds the phone that sets the time.
  Works on the computer: `crates/sleep` has the steps of `wake_every` and the kept data, whose tests damage every byte and stop at every write. `tools/board/tests/sleep.rs` has each pin that can wake the device or hold its level, and each that is refused. `scripts/project_test.sh` builds the program of the [page](../apps/docs/content/docs/sdk/sleep.md), sees too much kept data and wrong settings refused, and finds the `buttons` example the same to the byte afterwards.
  Works in the emulator, with a restart in place of sleep: `scripts/sleep_test.sh emulator` has deep sleep by time, a missed step, the kept data, a version on trial, an update, a write to flash, and a program that is damaged meanwhile and does not start.
  With signed start, `scripts/sleep_test.sh emulator signed` passes: each wake-up checks the signature, and one that was damaged during sleep is refused, also with a checksum that fits. Without signed start that program starts, so the test can fail.
  In Nano and in Lite with 1 MB, the four tests of sleep pass in the emulator too, since 2 January 2027.
  Light sleep in the idle time works in the emulator, with waiting in place of sleep: `scripts/light_sleep_test.sh emulator` has deadlines, the clock, wake locks with their warning, an interrupt in the middle, the supervisor, a version on trial that gets confirmed, and `auris inspect power`. Seven rules were broken on purpose, such as the correction of the clock or a lock, and it noticed each.
  The time of day works in the emulator, set over the cable: `scripts/clock_test.sh emulator` has `auris monitor`, `auris time set` and `auris inspect power`, a stand-in for a network, wrong sources, a restart, a crash and pretended sleep, and no thread that waits is late. Tests on the computer have the jumps, sources that disagree, drift, and a year with both changes of summer time. Twenty rules were broken on purpose for the tests on the computer, and three for the one in the emulator. That one missed two of them at first, and was extended until it noticed each.
  A release with a signed shell takes the time from the owner of the key, with `auris time set`. This works in the emulator and on the ESP32: `scripts/shell_test.sh emulator time` and `board time` have the right and a wrong key, a command that is sent twice, held back or kept for another session, times out of range, and releases without a clock or a shell.
  Sleep by itself works in the emulator: `after`, `wake_at`, `off_at`, `on_at`, `off_mode`, `sleep::used` and `sleep::before`, with the four devices of the proposal as examples. `scripts/schedule_test.sh emulator` has the time without use, a lock, a time to wake, three nights with the clock moved forward and back, and `auris inspect power`. The rules are tested on the computer, one of them beside a slow and simple second version. For these tests, 28 rules were broken on purpose, and all were noticed. In the emulator nine were broken, and one is not noticed there: the watchdog that pauses in a long light sleep, because the emulator has no such watchdog.
  Whether a wake-up by time keeps the device awake for the whole `after` is a setting, `timed_wake_is_use`. `scripts/schedule_test.sh emulator timed-wake` passes, and it has not run on the ESP32. The owner agreed to all decisions of the proposal on 2 January 2027.
  Works on the ESP32, with nothing wired to it and with [these results](../benchmarks/sleep-esp32.txt): `scripts/sleep_test.sh board`, `scripts/light_sleep_test.sh board`, `scripts/clock_test.sh board` and `scripts/schedule_test.sh board` pass. All 200 wake-ups from deep sleep came, once each. A small program begins 72 ms after the alarm, and one of almost the largest size after 445 ms. In light sleep the clock was less than 0.1 seconds off after 10 minutes. In deep sleep it is 0.3 to 0.6 % too fast. The first run found one fault in Auris: the second of two buttons to ground woke the device, but was reported as a wake-up by time. It is repaired, with a test on the computer.
  Missing: the current, which needs a meter. A press by a finger, also one that bounces or is very short. A whole night: the four scripts with `night` behind `board` have not run. Lite and Nano on the board, a wake-up with signed start, and `scripts/schedule_test.sh board timed-wake`.
- [ ] Device classes. *Being built. The plan was agreed on 29 December 2026.*
  Done when: one program file runs with two unlike light sensors, and another one with an LED on a pin, an LED on PWM and a strip of LEDs. Only the board file and the dependency change. The drivers come from the registry, and a wrong setting is refused with its file, line and reason. Real parts have shown it: both sensors next to a lux meter, and lights that a person sees.
  The [proposal](../proposals/device-classes.md) has the details and the twelve decisions. Its main points were tried outside this repository, on the computer and in the emulator, with simulated parts.
  Step 1 of 7, the shared package: built. It has the traits for lights and light sensors, simulated devices, and common tests that every driver has to pass. One program for a light runs on the computer with an LED on a pin and with the new driver for one on PWM. `hello` and `buttons` are the same to the byte. The common tests were tried with drivers that break the rules on purpose, and they found each fault. All of this is only simulated.
  Step 2, the board file names a driver from outside: built. A board file names a package that the project has added, with its class and options. Each refusal has a test, and the tests were tried with rules broken on purpose. All four pairs of versions of a class run through a board file, with a made-up version 2. On the ESP32 it was built and measured, and not run. All of it is only simulated. Step 3, two light sensors: built. `auris-bh1750` and `auris-veml7700` have the class. One program file, `examples/light.rs`, ran with each in the emulator, where only the board file and the dependency differ. The emulator has no sensor, so no value of light came out there. The values were checked only with simulated sensors on the computer, and with 50 rules broken on purpose. No real sensor was used. To test again: `scripts/light_test.sh`, and `cargo test` in each package. Step 4, the package in the registry: built. `scripts/registry_test.sh` publishes `auris-device` and both light sensor drivers into a registry of its own, changes the sensor in a project and runs both images in the emulator. A wrong tag and a second copy are refused. Nothing was published to the real registry, and no release of Auris from Git was used. Step 5, an RGB LED and a strip: the RGB LED is built, as `auris-rgb-led` on three PWM outputs, and only simulated. The output without pauses and `auris-ws2812` for a strip are built. On the ESP32, all bits for 300 LEDs were [read back from the pin](../benchmarks/led-strip-esp32.txt), and their times are inside the datasheet, also beside the radio and while flash is erased. `examples/lamp.rs`, one program for any light, ran there with an LED on a pin, one on PWM and a strip as one light. Nothing was connected, so no light was seen. To test again: `scripts/run.sh strip-test 120 "strip tests done"`. Step 6, real parts: not done. Step 7, temperature, humidity and distance: built. `auris-ds18b20` and `auris-vl53l0x` have their class, and the example `auris-sht3x` has those for temperature, humidity and both at once. The programs of today build without a change. Each driver passes the common tests with a simulated part. No real part and no board was used.
- [x] **D-01** One native driver and one C driver installed as packages and tested
  Proof: `scripts/package_test.sh board` makes a project outside this repository with a driver in Rust and one in C as packages, and passes on the ESP32, with [these results](../benchmarks/phase-5-esp32.txt). Each driver measures with a simulated sensor, and says on the real bus that nobody answers.
  Not covered: a real sensor of either kind. H-01 has the real parts.
- [ ] **P-01** Battery and mains builds work, and turning power off removes its code. *Partly done.*
  Done when: `scripts/project_test.sh` builds one program for a battery and for mains, and finds no power code in a program without the service. On the ESP32, the `power` example shows the voltage of a real battery next to that of a multimeter, changes its answer at both limits, and says mains when it is built for that. The record says whether the factory has stored a measurement of that chip's ADC, whether the board file had a calibration, and how far off the voltage was.
  Works: `scripts/project_test.sh` builds the `power` example both ways. The one for a battery holds the code of the service and the ADC, and the one for mains holds neither. The `buttons` example with the service added and taken out again gives the same image as before, to the last byte, and everything in it is on [the list](../scripts/buttons_only.py).
  On the ESP32: the `power` example starts for a battery and for mains, and says mains when it is built for that, with [these results](../benchmarks/phase-5-esp32.txt).
  Missing: a real battery next to a multimeter, and the answer at both limits.
- [ ] **R-01** The same source gives the same unsigned image on two computers

  Partly done: two unlike folders on one Mac give the same images of `hello`, `bench`, `bluetooth` and `c-driver-test`, which has C code, and the same bootloader. [What made them differ](same-image.md) is fixed. On the same Mac, a copy of the toolchain in another home folder gave the same hashes too, and `hello` and `kernel-test` start in the emulator. Open: `scripts/same_image_test.sh check` on a second computer. The changed `hello` and `c-driver-test` start on the ESP32.
  The shell of a release changed how the radio starts and who may use the ADC, so `bench` and `bluetooth` are other programs since then. [The hashes](../benchmarks/same-image.txt) were stored again on 30 December 2026, with the shell and the new drivers merged. Only those of `bench` and `bluetooth` changed. On the ESP32, both and `radio-start` [started](../benchmarks/shell-joined-esp32.txt) before this merge, with the images of `scripts/run.sh`. The images of these hashes did not run there.
- [x] **SH-01** The shell works on the board. No release has an open shell, and recorded, changed, repeated or foreign signatures run no command
  Proof: `scripts/shell_test.sh board` and `scripts/update_test.sh board shell` pass on the ESP32 in Micro, with [these results](../benchmarks/shell-joined-esp32.txt). `scripts/project_test.sh` tries each command that makes a release, and none makes one with an open shell.
  Not covered: a review of the code for signing in by an outside expert.

### M6 Auris Connect, over Bluetooth

- [ ] Pairing
- [ ] Permissions
- [ ] Reconnect
- [ ] Protocol document
- [ ] Second core, step 1: start and stop. Step 2 belongs to [Micro Plus](#mp-micro-plus-and-edge)
- [ ] **C1 to C4** Native Bluetooth API, device identity and ownership, Auris Device Protocol with Rust and Dart code from one schema, and state sync with control leases
- [ ] **C-01** 200 disconnects and reconnects with state restored, and unpaired requests refused

### M7 Auris OTA, over Bluetooth

- [ ] Paced transfer
- [ ] Resume
- [ ] Demo phone app
- [ ] **C5** Bulk transfer channel
- [ ] **O3, O4** Phone update with resume, and release commands
- [ ] **U-01** 50 updates. Wrong target, version, epoch and signature are each refused before any erase
- [ ] **U-02** 20 power cuts at each of the 11 points. The device always starts a valid image
- [ ] **U-03** A 704 KiB image transfers in under 4 minutes

### AR Application runtime

Between M7 and M8, so it is a part of v0.1. Agreed on 1 January 2027, in the
[proposal](../proposals/applications-and-profiles.md). An application is installed, replaced and removed
without a new firmware. Applications inside the firmware stay possible.

AR-14 to AR-17 do not wait for M7. They are one tree of [names](names.md) for what a device has, which applications will use
too. Agreed on 2 January 2027, in the [proposal](../proposals/resources-and-system.md). AR-15 to AR-17 need the files and the
pins of M5, so they reach `main` after those.

- [x] **AR-14** The tree of names, as a package that only reads: `crates/names`, with tests on the computer. No program uses it yet, and `hello` is the same to the byte
- [x] **AR-15** The system, the threads and the files in the tree, with commands in the shell
  Done in the emulator, in Micro, Nano and the smaller Lite, and [on the ESP32](../benchmarks/tree-esp32.txt) in Micro: `ls`, `cat` and `stat`, also in a signed release. Each value is compared with the command that shows it too. On the computer, a test compares the tree with the [page of names](names.md). It takes 4,080 bytes of flash and no memory of its own. To test again: `scripts/shell_test.sh emulator tree`.
- [ ] **AR-16** The devices of the board file in the tree
- [x] **AR-17** Move through the tree in `auris shell`, with `cd` and `pwd`
  Done on the computer, which remembers the folder and sends [whole paths](../apps/docs/content/docs/cli/shell.md#move-through-the-tree). The device does not grow for it. Passed with the shell of the device on a pretended cable, and in the emulator in Micro, Nano and the smaller Lite, also in a signed release. Not tried on the ESP32. To test again: `scripts/shell_test.sh emulator tree`.
- [ ] **AR-01** Measure and decide: a separate program runs on the ESP32, from flash and from RAM
- [ ] **AR-02** Interface between applications and the system, version 1
- [ ] **AR-03** SDK for applications, with `auris app create` and `auris app build`
- [ ] **AR-04** Package for an application, with its description and signature
- [ ] **AR-05** Flash layout with a place for applications: Micro with 4 MB
- [ ] **AR-06** Loader: start and stop one application
- [ ] **AR-07** Application manager: install, replace, remove and start by itself
- [ ] **AR-08** Checks before an application is installed and started
- [ ] **AR-09** Permissions of an application, and one owner for each pin and bus
- [ ] **AR-10** Several applications at once
- [ ] **AR-11** Commands for applications, in `auris` and in the device shell, with `systemctl` as an alias of `app`
- [ ] **AR-12** Gate A-01: a power cut at any point of install, replace and remove leaves a working device, and wrong packages are refused
- [ ] **AR-13** Gate A-02: three applications run for 24 hours. One is replaced, and one that crashes does not stop the others

### M8 Release v0.1

- [ ] Pump bench
- [ ] Comparison report
- [ ] Guide
- [ ] Signed release
- [ ] **K-01** 1,000 starts in a row, with no Espressif code outside the radio driver
- [ ] **B-01** The release image is at or under 704 KiB, and both memory regions are within budget
- [ ] **U-05**, the rest: the bootloader makes the same 1,000 starts, stays under 48 KiB, and its shared part builds for RISC-V
- [ ] **S-01** 24-hour bench run and the comparison report
- [ ] A wake lock that is held for too long is ended by force after a time limit, so that a mistake in a program cannot empty a battery. Today Auris only warns. Decided by the owner on 2 January 2027. The length is still open.
- [ ] **T-01** A new developer gets from install to a blinking light in 15 minutes, using only the guide
- [ ] All other gates still pass

### M9 Auris Connect, beyond Bluetooth

After v0.1.

- [ ] Wi-Fi
- [ ] Classic Bluetooth proof
- [ ] Radios working side by side
- [ ] Kit for outside radios
- [ ] Zigbee and Thread
- [ ] LoRa
- [ ] Cellular

These are C6 to C12.

### M10 Auris OTA, over Wi-Fi and for many devices

After v0.1. It needs Wi-Fi from M9.

- [ ] Updates over Wi-Fi
- [ ] Switching between connections during an update
- [ ] Staged rollout
- [ ] Updates over other networks
- [ ] Smaller updates

These are O6 to O10.

## MP Micro Plus and Edge

After v0.1. Micro Plus and Edge need two cores, or one that is fast enough and has enough memory. The
[rule](../proposals/applications-and-profiles.md#which-chip-gets-which-profile) was agreed on 1 January 2027.

- [ ] Plan for Micro Plus and Edge, with the limits for speed and RAM
- [ ] **MP-01** `auris new`, `auris build` and the start refuse a profile that the chip cannot have
- [ ] Second core, step 2: threads with a fixed core
- [ ] Threads that move between the cores
- [ ] **MP-02** Micro Plus runs on the ESP32
- [ ] **MP-03** Choose the core of an installed application

## AE Application ecosystem

After v0.1, and after Micro Plus.

- [ ] **AE-01** Messages between applications, and services
- [ ] **AE-02** Update one application over Bluetooth, with a trial and the way back
- [ ] **AE-03** Applications on the ESP32-C6
- [ ] **AE-04** Memory protection for applications on the ESP32-C6
- [ ] **AE-05** Plan for a sandbox
- [ ] **AE-06** Presets, with three reference applications
- [ ] **AE-07** Applications in Lite
- [ ] **AE-08** Find a fault in an installed application
- [ ] Registry for applications, presets and board files

## Nano and Lite, beside Micro

Not in the PRD for v0.1. Agreed on 27 December 2026, with the steps of the
[proposal](../proposals/nano-and-lite.md#steps). The results are in
[one file](../benchmarks/lite-and-nano-esp32.txt).

- [x] **L1** One layout for each profile.
  Proof: `ports/esp32/chip/src/layout.rs` is the only place with addresses, and its tests hold the places of all four layouts.
- [x] **L2** Lite runs, in 1 MiB and in 512 KiB.
  Proof on the ESP32: `kernel-test`, `start-test`, `crash-test` and `board-test` pass in both sizes, an update that hangs goes back, and the flash behind the profile is unchanged.
- [x] **L3** Lite keeps settings and takes signed updates by cable.
  Proof on the ESP32: the settings, and the part on the device that checks and writes a signed update, pass in both sizes, with [these results](../benchmarks/lite-updates-esp32.txt).
  Over the cable, `scripts/update_test.sh board` passes in both sizes, with [these results](../benchmarks/updates-over-cable-esp32.txt).
- [x] **N1** Smaller programs, without filler.
  Proof on the ESP32: `hello` takes about 40 KiB instead of 81, and in Micro it started 100 times in a row.
- [x] **N2** Nano runs, with one slot.
  Proof on the ESP32: the four tests of L2 pass. A write that was cut never starts, and the next `auris flash` repairs the board. The cut was a killed `auris flash`. Nobody has pulled the cable yet.
  The settings of Nano came later, and `storage-test` passes there too.
- [ ] **N3** Preview: the install page and the site say that Nano and Lite work, and what they lack. Not decided yet.

## After v0.1

MP and AE above, and then M9 and M10. Each of these gets a PRD of its own: a RISC-V board and a mobile SDK.
