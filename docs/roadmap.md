# Roadmap

Every planned phase of Auris Micro OS, as a checklist. Phases and item numbers come from
sections 16 to 18 of the PRD v0.2. Items numbered C and O are the work packages of two newer
plans, Auris Connect v0.2 and Auris OTA v0.1. Where those differ from the PRD, the PRD's
decisions stay: our own bootloader, only the radio driver from Espressif, and at most 704 KiB.

## Where we are now

*Updated 27 December 2026.*

| Phase | Items done | State |
|---|---|---|
| M0 Facts | 5 of 6 | 0.2 is partly done |
| M1 Kernel | 8 of 8 | Works on the ESP32 with only our own code. Three points to leave the phase: K-02 is partly done |
| M2 Radio contract | 2 of 6 | 2.1 and 2.2 are done. The Bluetooth controller starts on the ESP32. That has to be repeated with the newest kernel, see 2.3. The Bluetooth host and an example for a phone are built, and wait for the board |
| M3 Boards and SDK | 1 of 10 | The `auris` package and `hello`. `auris new`, `build`, `flash` and `monitor` take a project to a running board, and `auris doctor` checks the computer |
| M4 to M10 | none | Not started |

**Next: K-02**, the 24-hour run. The decision in 0.6 was
go and the chip basics are done, so the radio work in M2 can start too.

An item is ticked only when its "done when" was met by a test that was seen to pass. The tick
is set in the same commit as the work.

### Branches for the open items

A branch is created when its work starts. How branches work is described in
[branches.md](branches.md).

| Item | Branch | Merges into |
|---|---|---|
| 0.2 Setup on a clean computer | `feature/clean-setup` | `phase/0-facts` |
| K-02 Emulator and 24-hour run | `feature/long-tests`, merged. The result of the long run is still to come | `phase/1-kernel` |
| 2.3 Radio start-up | `feature/radio-copy`, merged. Board tests with the newest kernel are still to come | `phase/2-radio-contract` |
| 2.3 callback tests, 2.4 and 2.5 | `feature/bluetooth-host`. All board tests are still to come | `phase/2-radio-contract` |

## M0 Facts

- [x] **0.1 Read the board.**
  Done when: chip revision, flash size and module marking are recorded, and revision 3.0 or newer is confirmed.
  Proof: ESP32-WROOM-32, revision 3.1, 4 MB, in the [target file](../targets/esp32-wroom-32.toml) and the [board file](../boards/esp32-devkit-v1/board.toml).
- [ ] **0.2 Workspace and versions.** *Partly done.*
  Done when: one command installs the pinned toolchain, and builds run for host, ESP32 and RISC-V.
  Works: `scripts/check.sh` builds all three.
  Missing: `scripts/setup.sh` has never run on a computer without the toolchain.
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
  Proof: 455.6 KiB at `s` and 462.4 KiB at `z`, started and advertising on the ESP32, in [the result](../benchmarks/radio-size-a2a81739bc1e.txt). No phone has connected yet.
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

- [ ] **2.0 Reference.** Done when: a phone sees, connects to and pairs with the image from 0.5, and the memory it uses during that is written down.
- [x] **2.1 eFuse and random numbers.**
  Done when: the device address matches what espflash reports, and the driver says whether its noise source is on.
  Works: `efuse` and `random` in `ports/esp32/chip`. They read the address with its checksum, the Bluetooth fuse and the ADC calibration, and refuse random numbers unless the ADC's noise source or the radio is on. Host tests cover the decoding.
  Proof on the ESP32, at commit `cee4c15` by the times of the logs, which do not name it: `chip-test` printed the same factory address as `espflash board-info`. It also shows that the driver says "off" without a noise source and "ADC" with it, and that it refuses random numbers without one, also once somebody else takes the ADC.
  Not covered: no board test asks yet whether the driver says "radio" while the radio is on. Nothing here can tell real noise from numbers that only look random.
- [x] **2.2 Copy without `esp-hal`.**
  Done when: our copies of `esp-radio` and `esp-phy` build for Bluetooth on our own hardware layer and kernel, `scripts/own_code.sh` finds no `esp-hal`, and every other Espressif package that is left is listed with its reason.
  Proof: `ports/esp32/radio` builds for Bluetooth on our chip layer, runtime and kernel. `scripts/own_code.sh`, part of `scripts/check.sh`, finds no `esp-hal`, and refused it when it was added on purpose. Its [list](../ports/esp32/radio/ORIGIN.md) names what is left from Espressif, and what is not clear about the licences. [Sizes](../benchmarks/radio-start-374ca4e9c3f8.txt) next to those of 0.5.
  This item says only that it builds. What it does on the ESP32 is in 2.3.
- [ ] **2.3 Radio start-up.** *Partly done.*
  Done when: the library starts, calibration data is stored and reused, and each callback that the library calls for Bluetooth has a test on hardware. Callbacks that it never calls are listed.
  Works on the ESP32, at the same commit as in 2.1: `radio-start` ended with ok, in [the result](../benchmarks/radio-start-cee4c15a6961.txt). The controller ran after 226 ms, answered 10 commands, and heard 124 advertisements with its own advertising switched on. It reused calibration data that the start before had stored. The library called 33 of its 61 callbacks, and the 28 others are listed.
  Missing:
  - The same run with the newest kernel, which switches threads in another way. The run above was before that.
  - `callback-test` on the ESP32. It calls 55 of the 61 callbacks and checks what each does, but so far it has only passed in the emulator. It covers 32 of the 33. `radio-start` now checks the last one, `patch_apply`. The [list](../ports/esp32/radio/CALLBACKS.md) has all 61, with the 28 that were never called.
  - The callbacks during a connection. The list covers only the start, advertising and listening. The `bluetooth` example prints each new one.
  - Another device that sees its advertisements. The controller only accepted the commands for them.
  - The output of a start that measures and stores the calibration. Only the start after it was recorded.
- [ ] **2.4 Packet path.** *Built, not run on a board.*
  Done when: the Bluetooth host resets the controller and reads its version.
  Built: `auris-async` runs Embassy's executor in a kernel thread, `auris-bluetooth` connects the TrouBLE host to the radio driver, and the `bluetooth` example prints the version. Flow control lets the controller send at most 8 packets of data that the host has not read. The host's random numbers come from `random::fill`.
  Tested on this computer and in the emulator: two of the real hosts connect, pair and exchange data through this code, without a radio. There, 100 packets for a host that reads nothing for a while all arrive in order, and never more than 8 wait.
  Missing: the run on the ESP32. Only that shows whether the closed controller accepts the flow control. If it refuses, the example stops with an error.
- [ ] **2.5 First connection.** *Prepared.*
  Done when: a phone sees the device, and one connection holds for 1 hour. Size and memory are compared with 0.5.
  Built: the `bluetooth` example, a device named Auris that a phone can pair with. It counts connection time, lost connections and memory. Keys are not stored, and anyone near can pair at any time, so it is only for this test.
  Size: 390.9 KiB, 64.7 KiB less than in 0.5, in [the comparison](../benchmarks/bluetooth-fa7c9ffdc383.txt). Memory during a connection is not measured.
  Missing: everything with a phone.

## M3 to M10

The PRD does not split these phases into numbered items yet. That happens when a phase comes near.
The C and O items get their "done when" from their own plan at the same time. Where one covers
the same work as an item from the PRD, the two are joined then.

### M3 Boards and SDK

- [x] The `auris` package and the `hello` example.
  Done when: a project outside this repository runs threads and prints with this one package, without naming `esp-hal`, and a panic leaves a crash record.
  Proof on the ESP32: such a project printed every second, confirmed its trial, and went back to the last version after a panic and after a hang with all interrupts masked. Both left a record.
  Not covered: if only one thread hangs, the others go on, and the new version still confirms itself.
- [ ] I2C and ADC drivers
- [ ] Board file format and its checks
- [ ] Generated board module
- [ ] Test bench drivers
- [ ] Build report
- [ ] Core commands. *Partly done.* The [plan](../proposals/cli-and-workspace.md) is agreed.
  Works: `auris new`, `build`, `flash`, `monitor` and `doctor`. `scripts/check.sh` creates a project outside this repository, builds it, writes it to a stand-in for the board and tests the refusals. On the ESP32, such a project printed every second, data at 0x13000 stayed, an interrupted write was repaired by the next one, and `monitor` gave the same output as `scripts/listen.sh` in 20 starts each. `doctor --port` found the right chip, revision and flash size, and tests take away each thing that it checks.
  Missing: the others in PRD section 11. Until the first release, projects work only with a local copy of this repository.
- [ ] **H-01** All bench devices work through the generated board module
- [ ] **H-02** Every board check has one passing and one failing example
- [ ] **B-02** A buttons-only firmware contains no radio, ADC, update or battery code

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

- [ ] Package metadata
- [ ] Private registry
- [ ] C driver
- [ ] Power service
- [ ] **D-01** One native driver and one C driver installed as packages and tested
- [ ] **P-01** Battery and mains builds work, and turning power off removes its code
- [ ] **R-01** The same source gives the same unsigned image on two computers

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
