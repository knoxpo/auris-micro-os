<picture>
  <source media="(prefers-color-scheme: dark)" srcset="brand/logos/auris-micro-os-dark.svg">
  <img src="brand/logos/auris-micro-os-light.svg" alt="Auris Micro OS" width="220">
</picture>

# Auris Micro OS

A small real-time operating system in Rust, with its own kernel and bootloader. The first
supported chip is the ESP32, revision 3.0 or newer.

**Where the project stands:** see the [roadmap](docs/roadmap.md). **What is new:** see the [change log](CHANGELOG.md).

| Folder | Contents |
|---|---|
| `crates/` | The operating system, independent of the processor: the `auris` package that programs use, kernel, async tasks, Bluetooth, boot logic, updates, file system, settings, supervisor, crash records, the rules of the power service, of sleep and of the time of day, and the tree of names |
| `ports/` | What each chip needs: register access, start-up code, thread switching, bootloader, and the [Bluetooth radio](ports/esp32/radio/ORIGIN.md) |
| `targets/` | Supported chips and modules: processor, flash size, minimum revision |
| `boards/` | Supported boards: the wiring around one target, in [this format](docs/board-files.md) |
| `tools/` | Programs for your computer: the `auris` command, the checks of board files, the C compiler for packages, the image packer, and a reader for storage volumes |
| `crates/device/` | One interface for each kind of device, for programs and drivers. Lights and light sensors are the first |
| `drivers/` | Drivers for buttons, lights, a distance sensor, a temperature sensor and a voltage. They work on any chip |
| `testing/` | Parts that are only for the tests of Auris, such as a light that stands for a pump. No program gets them |
| `examples/` | Example and test programs that run on a board, an example of a package with a [driver in C](docs/c-drivers.md), and [two drivers for light sensors](docs/packages.md#two-light-sensors-that-stand-alone) that are made for a registry |
| `scripts/` | Setup, checks, benchmarks, running an example, and the install scripts and release of `auris` |
| `npm/` | The npm package that starts `auris` |
| `benchmarks/` | Stored measurements, with build ID and settings |
| `apps/docs/` | The [documentation site](apps/docs/README.md). To read it: `cd apps/docs && bun install && bun run dev` |
| `docs/` | The [roadmap](docs/roadmap.md) as a checklist, board files, [packages](docs/packages.md), [power](docs/power.md), the wiring of the test bench, the build report, how branches work, how a [release](docs/releasing.md) is made, how every computer makes the [same image](docs/same-image.md), the memory of the ESP32, the [names of resources](docs/names.md), [how settings are stored](docs/storage.md), and the [format of storage volumes](docs/storage-format.md) |
| `proposals/` | Plans. The one for Nano and Lite also has its results |
| `brand/` | Logo, icons, color tokens and guidelines: a v1.0 proposal, not yet approved |

```bash
scripts/setup.sh                                      # install the pinned toolchains (Apple silicon Mac)
scripts/check.sh                                      # test here and build for every target
scripts/run.sh hello 10                               # run an example; overwrites flash up to the end of slot A, 1 MiB
scripts/run.sh kernel-test 60 "kernel tests done"     # test the kernel on the board
scripts/run.sh chip-test 30 "chip tests done"         # test timer, interrupts, pins, random numbers and watchdog on the board
scripts/run.sh board-test 20 "board tests done"        # test the pins, bus and ADC of a generated board module
scripts/run.sh spi-test 30 "spi tests done"            # test SPI, with nothing wired to its pins
scripts/run.sh io-test 120 "io tests done"              # test all peripherals at once, with nothing wired
scripts/run.sh radio-io-test 480 "radio io tests done"  # test them beside the radio, and what it loses
scripts/run.sh strip-test 120 "strip tests done"       # read every bit for a strip of 300 LEDs back, also beside the radio
scripts/run.sh panic-test 40 "panic tests done"         # panic with PWM on, and see that it stays off through the restart
scripts/run.sh onboard 120 "onboard: button ok"        # the button and the light on the board; you press BOOT
scripts/run.sh power 20 "power ready"                 # battery or mains, and whether there is enough
scripts/run.sh bench 120 "bench: ok"                  # the test bench: buttons, lights, distance and voltage
HOST=chip_test.py scripts/run.sh chip-test 120        # also serial input, and the clock against your computer's
scripts/run.sh bus-test 60 "bus tests done"           # test I2C and the ADC, with nothing wired to the board
scripts/run.sh flash-test 180 "flash tests done"      # test the flash driver, and time erasing and writing
scripts/run.sh storage-test 60 "storage tests done"   # store settings and pairing keys, and restart
scripts/run.sh volume-test 180 "volume tests done"    # the same files in RAM and in flash, with resets while it writes
scripts/run.sh files 10 "files done"                  # a list of starts in flash and in RAM, with auris::storage
scripts/run.sh signature-test 30 "signature: ok"       # check a signature on the board, and how long that takes
scripts/run.sh ota-test 90 "ota tests done"           # update itself with a signed copy, and restart
scripts/update_test.sh board                          # sign updates and send them over the cable with `auris ota`
scripts/update_test.sh board load                     # measure that, and do it beside much text and after a flood of requests
scripts/update_test.sh board resets 5                 # reset the board at 5 random moments of updates
scripts/update_test.sh board cuts                     # tell you when to pull the USB cable during 6 updates
scripts/recovery_test.sh board                        # damage every slot, and bring a new program over the cable
scripts/signed_start_board.sh                         # turn signed start on and off, and see what it refuses
scripts/run.sh supervisor-test 60 "supervisor tests done"  # stop checking in and hang on purpose; restarts three times
scripts/run.sh trial-test 180 "trial tests done"      # the self-test after an update, and the security epoch
scripts/run.sh callback-test 30 "callback-test: ok"   # test what the radio driver does for the closed library
scripts/run.sh c-driver-test 20 "c driver tests done" # test a driver in C with a simulated sensor
scripts/run.sh async-test 60 "async-test: ok"         # test async tasks, and the Bluetooth host without the radio
scripts/run.sh radio-start 60 "radio-start: ok"       # start the Bluetooth controller
scripts/run.sh bluetooth 7200 "bluetooth: ok"         # a device for a phone; ends after 1 hour of one connection
AURIS_FS_FIRST=100 AURIS_FS_SEEDS=60 cargo test --release -p auris-fs  # 60 new rounds of random work for the file system
scripts/fs_size.sh                                    # measure how much code, RAM and stack the file system takes
scripts/benchmark.sh                                  # measure the kernel and store the results
scripts/stress.sh minute                              # stress the kernel for a minute, then test the test
scripts/stress.sh 86400                               # the same for 24 hours; the board is taken all that time
scripts/same_image_test.sh                            # build twice in unlike folders, and compare the images
scripts/setup.sh emulator                             # optional: get Espressif's emulator
scripts/signed_start_test.sh                          # signed start and the chip's secure boot there, never on a board
scripts/emulator.sh kernel-test 60 "kernel tests done"  # run an example there, without a board
scripts/update_test.sh emulator                       # the updates over the cable, there
scripts/shell_test.sh emulator                        # the shell on the device, with auris shell, there
scripts/log_test.sh emulator                          # the compact log, with auris monitor, there
scripts/recovery_test.sh emulator                     # the recovery over the cable, there, also after an end in the middle
```

The test commands fail if the board reports a failure, or if the program crashes or restarts without
a plan. Some tests also erase flash above the first 1 MiB: `flash-test` and `ota-test` all of slot
B, `trial-test` the same and all settings, `storage-test` the settings and pairing keys, 64 KiB from
`0x1E0000`, and `crash-test` the crash records from `0x1F0000`. `supervisor-test` and `trial-test`
add crash records. `volume-test` erases the 2 MiB for volumes from `0x200000`, and `files` uses the first 64 KiB of them. `kernel-test`, `bus-test`, `chip-test`, `volume-test` and `ota-test` use 4 KiB at `0x019000`,
which is reserved. `update_test.sh` erases both slots, the slot choice, the progress of updates and
all settings, and leaves a security epoch in there. `recovery_test.sh board` erases everything from the start of flash to the end of
the last slot, in Micro up to `0x1E0000`, and ends in slot A. `ota-test` ends in slot B, and
`trial-test` too. The next `run.sh` or `auris flash` starts from slot A again.

`AURIS_PROFILE=lite-1m`, `lite-512k` or `nano` before `scripts/run.sh` or `scripts/emulator.sh` runs
an example in the flash layout of Lite or Nano. Then nothing beyond the first 1 MiB, 512 KiB or 256
KiB is written. Lite and Nano have no reserved flash, so there the tests that need 4 KiB use the
first ones of the settings. In Nano, each `run.sh` also empties the settings, crash records and
factory data, because they are in front of the slot. Nano has no slot B: `flash-test` erases the
settings and leaves out what needs more sectors than those two, `storage-test` has no pairing keys,
and `ota-test` and `trial-test` do not build. Lite and Nano have no place for volumes in flash, so there
`volume-test` only uses RAM.
[What ran on the ESP32 and what did not](proposals/nano-and-lite.md).

A result of `stress.sh` is pass, fail or inconclusive. If the board lost power or its output did
not reach the computer, it is inconclusive, and the run has to be repeated. In the emulator, a
test that cannot work there prints `skip` with the reason, and is never counted as passed. A
result from there says nothing about the hardware.

**Bluetooth** works in the `bluetooth` example: an iPhone has paired with it and stayed connected for
[an hour](benchmarks/bluetooth-hour-iphone-227fd1c.txt).
[This page](apps/docs/content/docs/connect/first-connection.md) shows how to try it. The `auris` package
has no Bluetooth for your program yet. Images with the radio hold Espressif's closed libraries, and
[a list](ports/esp32/radio/ORIGIN.md) says which, and what is still open about their licences.

To start a project of your own, you need no copy of this repository:

```bash
curl -fsSL https://github.com/knoxpo/auris-micro-os/releases/download/v0.1.0-preview.2/install.sh | sh
auris setup                  # what is missing for the ESP32, and asks before it installs
auris new                    # asks for name, profile and board
cd device && auris flash --monitor
```

This is a preview. The [releases page](https://github.com/knoxpo/auris-micro-os/releases) shows every version.
[Installing](docs/install.md) has the line for Windows and npm, and what a preview means.

`auris` alone shows a list of what you can do in the folder. In a terminal it asks for what is
missing, and then shows the same command without questions, such as
`auris new device --profile micro --board esp32-devkit-v1`. It never asks
in a script: with `--json`, `--no-input`, `AURIS_NO_INPUT=1`, `CI=1`, without a terminal, or if its
output goes to a file or a pipe, a missing answer ends with exit code 2 and the name of the option.

`auris --help` lists the commands, and `auris flash --help` explains one. For completion with the
Tab key, put the command in your PATH and see `auris completion --help`.

`auris flash` builds, writes the program and the bootloader to the ESP32, and restarts it.
`--monitor` then shows the output until Ctrl-C. Radio calibration, factory data and slot B on
the board stay, but an update in slot B no longer starts. `--dry-run` shows all this without
touching the board, and `--no-build` writes the last build again. `auris monitor` alone
restarts the board and shows its output. For scripts, `--seconds` and `--until` end it.

`auris monitor --screen` and `auris flash --monitor --screen` show the output on a full screen
instead. There you can scroll back, search, pause, restart the board, and save the output with a
key. `?` shows the keys. It connects again when the adapter comes back. `--save <file>` writes the
output to a file, with and without `--screen`. On the board, the full screen
was tried once: writing, restarting, searching, pausing and `--save`. The rest was tried only with a
stand-in, such as the key that saves and an adapter that is unplugged.

If something does not work, `auris doctor` checks the compilers, the linker, espflash and, inside
a project, its settings and its Auris, and says how to fix what is wrong. With `--port` it also
checks the board, which restarts it. It installs nothing, and works outside a project too.
`auris setup` installs what is missing, and `auris setup --dry-run` only shows it. It never replaces a toolchain that is
there. `auris tools list` shows [every version](apps/docs/content/docs/cli/tools.md) on the computer.

macOS on Apple silicon is the only system where all this was tried. On Linux and on Windows x64,
`setup`, `new`, `build` and `doctor` work on GitHub's computers. Nobody has used a board there yet, and on
Windows `flash`, `monitor` and the questions have not been tried at all.

`auris build` only compiles the program and the bootloader, checks both, and writes
`target/auris/flash.bin`. Its [report](docs/build-report.md) shows what takes flash and memory, and
why it is there. A program over a limit fails with exit code 4. It finds the ESP32 compiler and linker by itself. Do the first build
without `--locked`: it adds the project itself to `Cargo.lock` and drops the packages that it
does not use. The versions stay the same, and later builds can use `--locked`.

Most of these commands need no board, and those about board files no compiler either:

| Command | Does |
|---|---|
| `auris board check` | Checks the settings and the board file, or one board file that you name |
| `auris board init` | Starts another [board file](docs/board-files.md) in the project |
| `auris inspect pins` | Shows which pins are used and which are free |
| `auris inspect memory` | Builds, and shows what takes the memory |
| `auris inspect crashes` | Reads the crash records from the board, which has to be connected, and restarts it |
| `auris inspect tasks` | Asks the running program for its threads, how deep their stacks went and, with the feature `task-times`, their processor time |
| `auris inspect power` | Asks the running device how it sleeps, what keeps it awake, its time and its battery, and when it sleeps by itself. The program needs the shell |
| `auris time set` | Gives the running device the time of this computer. `auris flash`, `auris monitor` and `auris shell` do that by themselves |
| `auris time zone <place>` | Prints the line of a time zone for `auris.toml` |
| `auris explain <what>` | Says what a code such as HW-001 means, or builds and says why a package, a driver or a device's code is in the program |

After an update of this folder, build the `auris` command again.

If there is more than one USB serial adapter, `auris` asks for the board's port. In scripts, choose it with `--port` or
`AURIS_PORT` for the `auris` command, and with `PORT` for the scripts. Where several people or
agents share the board, put `<this folder>/scripts/board.sh` in front of `auris flash` and
`auris monitor`, so that they [take turns](docs/branches.md#sharing-the-test-board).

## Contributing

Changes are welcome, from a corrected word to a new driver, and many need no board.
[Contributing](CONTRIBUTING.md) says how to find a ticket, make the change and send it in.

Whatever you send in is under the licence of the files that it belongs to. You keep the copyright of
your work.

## Sponsors

Auris is free and open. People, schools and companies can support the work through
[GitHub Sponsors](https://github.com/sponsors/knoxpo), each month or once. The money goes to Knoxpo, where Auris is made.

Tests on real hardware are what is missing most: a second board for secure boot, and real parts for the
[test bench](docs/bench.md). The [roadmap](docs/roadmap.md) says what each item still waits for. Sponsors do not
decide what goes into it.

## Licence

Auris is under the [Mozilla Public License 2.0](LICENSE). Your own program stays yours, open or
closed. If you change files of Auris and give or sell the result, you share those files under the
same licence.

The examples, and what `auris new` writes, are under MIT or Apache-2.0. [Licences](LICENSING.md) has
the details, and names the parts that come from other projects.
