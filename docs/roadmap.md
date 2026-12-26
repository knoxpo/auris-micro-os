# Roadmap

Every planned phase of Auris Micro OS, as a checklist. Phases and item numbers come from
sections 16 to 18 of the PRD v0.2.

## Where we are now

*Updated 26 December 2026.*

| Phase | Items done | State |
|---|---|---|
| M0 Facts | 2 of 6 | 2 more partly done |
| M1 Kernel | 7 of 8 | Works on the ESP32, but still starts through Espressif's `esp-hal` |
| M2 Radio contract | none | Not started |
| M3 Boards and SDK | 1 of 10 | The `auris` package and `hello`. `auris new`, `build`, `flash` and `monitor` take a project to a running board |
| M4 to M8 | none | Not started |

**Next: 0.5**, the radio size test, and then the decision in 0.6. It comes first because it is
the only item that can stop the plan. After that, 0.3 and 1.0 together replace `esp-hal`.

An item is ticked only when its "done when" was met by a test that was seen to pass. The tick
is set in the same commit as the work.

### Branches for the open items

A branch is created when its work starts. How branches work is described in
[branches.md](branches.md).

| Item | Branch | Merges into |
|---|---|---|
| 0.2 Setup on a clean computer | `feature/clean-setup` | `phase/0-facts` |
| 0.3 Own start-up code | `feature/own-start-up` | `phase/0-facts` |
| 0.5 Radio size test | `feature/radio-size-test` | `phase/0-facts` |
| 0.6 Go or no-go | `feature/go-or-no-go` | `phase/0-facts` |
| 1.0 Chip basics | `feature/chip-basics` | `phase/1-kernel` |
| K-02 Emulator and 24-hour run | `feature/long-tests` | `phase/1-kernel` |
| K-03 Thread switch speed | `feature/faster-switch` | `phase/1-kernel` |
| M3 `auris` package and starter | `feature/auris-package` | `phase/3-boards-and-sdk` |
| M3 `auris new` | `feature/cli-new` | `phase/3-boards-and-sdk` |
| M3 `auris build` | `feature/cli-build` | `phase/3-boards-and-sdk` |
| M3 `auris flash` and `auris monitor` | `feature/cli-flash` | `phase/3-boards-and-sdk` |

## M0 Facts

- [x] **0.1 Read the board.**
  Done when: chip revision, flash size and module marking are recorded, and revision 3.0 or newer is confirmed.
  Proof: ESP32-WROOM-32, revision 3.1, 4 MB, in the [target file](../targets/esp32-wroom-32.toml) and the [board file](../boards/esp32-devkit-v1/board.toml).
- [ ] **0.2 Workspace and versions.** *Partly done.*
  Done when: one command installs the pinned toolchain, and builds run for host, ESP32 and RISC-V.
  Works: `scripts/check.sh` builds all three.
  Missing: `scripts/setup.sh` has never run on a computer without the toolchain.
- [ ] **0.3 Bare start.** *Partly done.*
  Done when: our own start-up code, with no Espressif package linked, prints the revision and reset reason, and the memory map is compared with the PRD.
  Works: `bare-start` prints both, and finds the 96 KiB of upper data RAM where the PRD expects it.
  Missing: our own start-up code. The program links `esp-hal`. Instruction RAM is not compared yet.
- [x] **0.4 Own bootloader and slots.**
  Done when: with no Espressif package linked, it starts a good image from either slot, refuses a damaged one, and goes back when a new one is not confirmed. Images are loaded over serial.
  Proof on the ESP32: good images confirmed from slot A and slot B, an image with one flipped bit refused, and a hanging update rolled back.
- [ ] **0.5 Radio size test.**
  Done when: the size and memory of Espressif's Bluetooth example, with pairing on, are reported at `s` and `z`. Throwaway code.
- [ ] **0.6 Go or no-go.**
  Done when: one page gives the numbers and the decision. Up to 504 KiB: go. Up to 568 KiB: go, with a plan for the difference. Above that: stop.

## M1 Kernel

The board results below were measured with `esp-hal` doing the start-up and interrupt entry.
All of them must be repeated once 1.0 has replaced it.

- [ ] **1.0 Chip basics: clocks, timer, interrupt routing, serial, pins.** *Partly done.*
  Done when: 240 MHz is confirmed against an outside clock, and a pin, a timer interrupt and serial input all work, with no Espressif package linked.
  Works: our own serial output and watchdog, both used by the bootloader.
  Missing: our own clocks, timer interrupt, interrupt routing, pins and serial input, and the outside clock check.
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

- [ ] **K-02** All kernel tests pass on host, emulator and hardware, and a 24-hour stress run misses no wake-up. *Partly done.* Missing: the emulator and the 24-hour run.
- [ ] **K-03** Speed and memory targets met. *Partly done.*
  Met: interrupt to waiting thread 12.0 µs (limit 20), kernel memory 2.6 KiB (limit 4).
  Missed: thread switch 11.8 µs (limit 5).
- [x] **K-04** The kernel builds for RISC-V with no change to portable code. Proof: `scripts/check.sh`.

## M2 Radio contract

- [ ] **2.1 eFuse and random numbers.** Done when: the device address matches what espflash reports, and the driver says whether its noise source is on.
- [ ] **2.2 Callback table.** Done when: each of the 45 non-Wi-Fi callbacks has a test on hardware, without the library.
- [ ] **2.3 Radio start-up.** Done when: the library starts, and calibration data is stored and reused.
- [ ] **2.4 Packet path.** Done when: the Bluetooth host resets the controller and reads its version.
- [ ] **2.5 First connection.** Done when: a phone sees the device, and one connection holds for 1 hour. Size and memory are compared with 0.5.

## M3 to M8

The PRD does not split these phases into numbered items yet. That happens when a phase comes near.

### M3 Boards and SDK

- [x] The `auris` package and the `hello` example.
  Done when: a project outside this repository runs threads and prints with this one package, without naming `esp-hal`, and a panic leaves a crash record.
  Proof on the ESP32: such a project printed every second, confirmed its trial, and went back to the last version after a panic and after a hang. Both left a record.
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

### M4 Update core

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

### M5 Packages and power

- [ ] Package metadata
- [ ] Private registry
- [ ] C driver
- [ ] Power service
- [ ] **D-01** One native driver and one C driver installed as packages and tested
- [ ] **P-01** Battery and mains builds work, and turning power off removes its code
- [ ] **R-01** The same source gives the same unsigned image on two computers

### M6 Bluetooth service

- [ ] Pairing
- [ ] Permissions
- [ ] Reconnect
- [ ] Protocol document
- [ ] Second core, steps 1 and 2
- [ ] **C-01** 200 disconnects and reconnects with state restored, and unpaired requests refused

### M7 Update over Bluetooth

- [ ] Paced transfer
- [ ] Resume
- [ ] Demo phone app
- [ ] **U-01** 50 updates. Wrong target, version, epoch and signature are each refused before any erase
- [ ] **U-02** 20 power cuts at each of the 11 points. The device always starts a valid image
- [ ] **U-03** A 704 KiB image transfers in under 4 minutes

### M8 Release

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

## After v0.1

Each gets a PRD of its own: a RISC-V board, Wi-Fi, a public registry, free thread movement,
a mobile SDK, and the other profiles.
