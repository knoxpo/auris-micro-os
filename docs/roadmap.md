# Roadmap

Every planned phase of Auris Micro OS, as a checklist. Phases and item numbers come from
sections 16 to 18 of the PRD v0.2. Items numbered C and O are the work packages of two newer
plans, Auris Connect v0.2 and Auris OTA v0.1. Where those differ from the PRD, the PRD's
decisions stay: our own bootloader, only the radio driver from Espressif, and at most 704 KiB.

## Where we are now

*Updated 28 December 2026.*

| Phase | Items done | State |
|---|---|---|
| M0 Facts | 6 of 6 | Done |
| M1 Kernel | 8 of 8 | Works on the ESP32 with only our own code. Three points to leave the phase: K-02 is partly done |
| M2 Radio contract | 6 of 6 | Done, and in `main`. An iPhone paired with the ESP32, and stayed connected for an hour. The `auris` package has no Bluetooth yet |
| M3 Boards and SDK | 6 of 10 | The `auris` package and `hello`. Every build reports its size, memory and contents. Board files are checked, and become a module for the program, which works on the ESP32. `auris new`, `build`, `flash` and `monitor` take a project to a running board, and `auris doctor` checks the computer |
| M4 Auris OTA core | none | Not started |
| M5 Packages and power | 3 of 9 | `auris build` checks what a package says about itself, and drivers can be in C, which works on the ESP32. The power service is partly done |
| M6 to M10 | none | Not started |

**Next: M4**, updates over serial. The 24-hour run of K-02 and the real parts of H-01 come later.

An item is ticked only when its "done when" was met by a test that was seen to pass. The tick
is set in the same commit as the work.

### Branches for the open items

A branch is created when its work starts. How branches work is described in
[branches.md](branches.md).

| Item | Branch | Merges into |
|---|---|---|
| K-02 Emulator and 24-hour run | `feature/long-tests`, merged. The result of the long run is still to come | `phase/1-kernel`, in `main` |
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
  Proof: `kernel-test` on the ESP32.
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
  `kernel-test`, `start-test` and `crash-test` passes except 12 tests that cannot work there and
  are skipped: it loses an alarm whose time has already passed, erases flash at once, counts
  instructions instead of time, has no working watchdog, and does not stop a stack that is too
  full or a jump into data. All 12 pass on the board.
  `stress-test` found no fault on the board in 1,800 seconds, with 7.6 million waits. It notices ten faults made on purpose.
  With a kernel that now and then does not wake a waiter, on seven different paths, it failed each
  time, mostly at the first loss. It does not see a loss that the next wake-up repairs within a
  fraction of a millisecond.
  Missing: the 24-hour run. In a clean checkout of `phase/1-kernel`, with the board connected and
  the Mac on power with its lid open: `scripts/stress.sh 86400`. The result goes to `benchmarks/`.
  Decided on 27 December 2026: the 6 of these 12 that belong to `kernel-test` may be skipped in the
  emulator. They are the length of a flash window, waking right after one, the clock wrap, and the
  10 µs limits for threads, interrupts and switches. Any other skip there needs a new decision.
- [x] **K-03** Speed and memory targets met.
  Proof on the ESP32, in [the result](../benchmarks/esp32-5b446970b735.txt), each for 99 of 100 samples: thread switch 4.0 µs (limit 5), interrupt to waiting thread 5.2 µs (limit 20). Kernel memory is 3.3 KiB (limit 4). The longest single switch of 10,000 took 6.1 µs. It is the very first one, whose code still comes from flash. All others stayed below 5 µs.
  A thread that gives up the processor itself now switches inside the call, without an interrupt. So a waiting thread has either called the kernel or was interrupted. `kernel-test` mixes both in every order, with interrupts of level 1 to 3 at any moment, and no register changed in 1.5 million switches. 19 breakages on purpose were each noticed.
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
  Missing: `bench` with the real parts, a ruler beside the distance and a multimeter beside the voltage. What ST's own code sets up in the VL53L0X, and what it writes before each start, is left out, so its range and accuracy are not known, and only a real sensor can show whether it measures at all. Buttons look every 5 ms, and use neither the edge interrupt nor the wake-up yet.
- [x] Build report
  Done when: `auris build` shows image size, each memory region with stacks and heap, the largest parts, what is in the image and why, and what is left out, as text and as stable JSON, and ends with exit code 4 when a budget is exceeded.
  Proof: `scripts/project_test.sh` fills the program to exactly 704 KiB, and the upper data RAM, the instruction RAM and the RTC memory to the last byte. That builds, and a little more is refused each time. The main data RAM goes to within 63 bytes, and the next step of 64 is refused. The [page](build-report.md) describes the JSON, and a test keeps its fields.
  Not covered: the bootloader's 48 KiB only have a test with numbers. If a memory region overflows, there is no report, only the message. Auris has no heap yet, so that number was seen only in a test with made-up data.
- [ ] Core commands. *Partly done.* The [plan](../proposals/cli-and-workspace.md) is agreed.
  Works: `auris new`, `build`, `flash`, `monitor` and `doctor`. `auris` alone shows a list, `new` asks for what is missing, and the Tab key completes. `scripts/check.sh` creates a project outside this repository, builds it, writes it to a stand-in for the board and tests the refusals. On the ESP32, such a project printed every second, data at 0x13000 stayed, an interrupted write was repaired by the next one, and `monitor` gave the same output as `scripts/listen.sh` in 20 starts each. `doctor --port` found the right chip, revision and flash size, and tests take away each thing that it checks.
  Works too: `auris monitor --screen`, a full screen that scrolls, searches, pauses, saves, and connects again by itself. Tests in pseudo terminals with a stand-in for the board cover it. On the ESP32, `flash --monitor --screen` wrote a program, showed it, restarted the board with a key, searched, paused, and saved with `--save`. Not tried there: the key that saves, and pulling out a real adapter.
  Works too, on this Mac only: `scripts/install.sh` and the npm launcher, with files that `scripts/release.py` built and a server on the same computer. See [installing](install.md).
  Works on Linux x64 and arm64 and on Windows x64, on [GitHub's computers](https://github.com/knoxpo/auris-micro-os/actions/runs/52092342563): `auris setup` with the real compiler, `new`, `build`, `doctor`, and the install scripts. On Linux, all tests of the command pass too.
  The [release workflow](https://github.com/knoxpo/auris-micro-os/actions/runs/52103146967) ran on `main` on 27 December 2026 without publishing, and all its jobs passed.
  Not tried: a board on Linux or Windows, `flash`, `monitor` and the questions on Windows, and publishing.
  Missing: a normal release. The first preview, 0.1.0-preview.1, is prepared, and the [releases page](https://github.com/knoxpo/auris-micro-os/releases) shows whether it is out. The other commands in PRD section 11 are missing too.
- [ ] **H-01** All bench devices work through the generated board module. *Partly done.*
  Written: the [board file](../boards/esp32-bench/board.toml), the `bench` example with the states of the pump bench that need no radio, and [the wiring](bench.md). It names what is missing and goes on with the rest. Its states have tests that ran on the host. On the ESP32 without parts, it names all seven devices as missing.
  Pump and valve are on GPIO19 and GPIO18, not on 25 and 26 as in the PRD, because those two belong to the second ADC.
  With what is on the board, without wiring: the `onboard` example is written for the BOOT button and the light at D2. It starts on the ESP32, and somebody still has to press the button.
  Missing: the real parts. Done when `bench` prints `bench: ok`, by the steps in [bench.md](bench.md#test-it).
- [x] **H-02** Every board check has one passing and one failing example.
  Proof: HW-001 to HW-009 and HW-101 to HW-103 in `tools/board/tests/checks`, run by `scripts/check.sh`.
- [x] **B-02** A buttons-only firmware contains no radio, ADC, update or battery code.
  Proof: `scripts/project_test.sh` builds the `buttons` example as a project. Its report finds none of the four, and every package and Auris file in it is on [a list](../scripts/buttons_only.py). With four stand-in packages for such code, the build and the list both refuse it. `auris build` makes [this check](build-report.md#optional-code) for every project.
  The ADC code of Auris is found too, in a project that has a voltage in its board file, and the battery code in one with the power service. Not covered: there is no real code for updates yet. In a throwaway merge before M2 was done, the check also found the radio code, which is in `main` now. It goes by names, so new code needs a name that says what it is.

### M4 Auris OTA core, over serial

- [ ] Own flash driver
- [ ] Signing
- [ ] Update sequence
- [ ] Storage
- [ ] Diagnostics
- [ ] Supervisor
- [ ] Serial recovery in the bootloader
- [ ] Secure boot, on the spare board only
- [ ] **U-04** Serial recovery works with both slots damaged
- [ ] **U-05**, signed part: a signed start and a refused start are both shown on the spare board
- [ ] Power cuts at points 1 to 11 of the update, over serial
- [ ] **O0 to O2, O5** Signed release format, receive, resume, trial, confirm, roll back, and health and power checks

### M5 Packages and power

- [x] Package metadata
  Done when: a package says in its `Cargo.toml` what it is and what it needs, the drivers of Auris do so, `auris build` refuses a package that does not fit the project with its file, line and reason, and each rule has an example that passes and one that does not.
  Proof: `tools/board/tests/packages.rs` has the rules. `scripts/project_test.sh` builds a project with such a package, and sees it refused three times before anything is compiled. The [page](packages.md) describes the format.
  The settings are those of the example in section 9.2 of the PRD. `profiles`, `uses`, `buffer_bytes`, `target` of a board, and the types `analog-input` and `i2c` were added to them.
  Not covered: what a driver says about its stack, buffers and heap is not compared with anything, and neither are `interrupt` and `exclusive`. Auris has no device interface yet, so that check was seen only with made-up packages. The checks for a missing bus or analog input were seen only with made-up targets. A board file cannot name the driver of another package yet.
- [ ] Private registry. *Proposed, not agreed.*
  The [proposal](../proposals/private-registry.md) recommends plain files in a private Git repository, with no server. It was tried on one Mac, with a copy of the registry on the same computer.
  Missing: the owner's decisions at its end, and all of the building.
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
  Missing: wake locks and `auris inspect power`. They keep a chip awake, and Auris has no sleep yet. A fuel gauge has no driver either, so no program can show a percentage.
- [ ] Device shell. *Agreed, not started.*
  The [proposal](../proposals/device-shell.md) describes commands on a running device, over the cable, with `auris shell` or any serial terminal. A release has it only by choice, and then with signed commands.
  Missing: all of the building. It starts when phase 4 is in `main`.
- [x] **D-01** One native driver and one C driver installed as packages and tested
  Proof: `scripts/package_test.sh board` makes a project outside this repository with a driver in Rust and one in C as packages, and passes on the ESP32, with [these results](../benchmarks/phase-5-esp32.txt). Each driver measures with a simulated sensor, and says on the real bus that nobody answers.
  Not covered: a real sensor of either kind. H-01 has the real parts.
- [ ] **P-01** Battery and mains builds work, and turning power off removes its code. *Partly done.*
  Done when: `scripts/project_test.sh` builds one program for a battery and for mains, and finds no power code in a program without the service. On the ESP32, the `power` example shows the voltage of a real battery next to that of a multimeter, changes its answer at both limits, and says mains when it is built for that. The record says whether the factory has stored a measurement of that chip's ADC, whether the board file had a calibration, and how far off the voltage was.
  Works: `scripts/project_test.sh` builds the `power` example both ways. The one for a battery holds the code of the service and the ADC, and the one for mains holds neither. The `buttons` example with the service added and taken out again gives the same image as before, to the last byte, and everything in it is on [the list](../scripts/buttons_only.py).
  On the ESP32: the `power` example starts for a battery and for mains, and says mains when it is built for that, with [these results](../benchmarks/phase-5-esp32.txt).
  Missing: a real battery next to a multimeter, and the answer at both limits.
- [ ] **R-01** The same source gives the same unsigned image on two computers

  Partly done: two unlike folders on one Mac give the same images of `hello`, `bench`, `bluetooth` and `c-driver-test`, which has C code, and the same bootloader. [What made them differ](same-image.md) is fixed. On the same Mac, a copy of the toolchain in another home folder gave the same hashes too, and `hello` and `kernel-test` start in the emulator. Open: `scripts/same_image_test.sh check` on a second computer, and on the ESP32 a start of the changed `bluetooth`. The changed `hello`, `bench` and `c-driver-test` start there.
- [ ] **SH-01** The shell works on the board. No release has an open shell, and recorded, changed, repeated or foreign signatures run no command

### M6 Auris Connect, over Bluetooth

- [ ] Pairing
- [ ] Permissions
- [ ] Reconnect
- [ ] Protocol document
- [ ] Second core, steps 1 and 2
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

### M8 Release v0.1

- [ ] Pump bench
- [ ] Comparison report
- [ ] Guide
- [ ] Signed release
- [ ] **K-01** 1,000 starts in a row, with no Espressif code outside the radio driver
- [ ] **B-01** The release image is at or under 704 KiB, and both memory regions are within budget
- [ ] **U-05**, the rest: the bootloader makes the same 1,000 starts, stays under 48 KiB, and its shared part builds for RISC-V
- [ ] **S-01** 24-hour bench run and the comparison report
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

## After v0.1

M9 and M10 above. Each of these gets a PRD of its own: a RISC-V board, a public registry, free thread movement,
a mobile SDK, and the other profiles.
