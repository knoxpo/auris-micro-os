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
| `crates/` | The operating system, independent of the processor: the `auris` package that programs use, kernel, async tasks, Bluetooth, boot logic, crash records, the rules of the power service |
| `ports/` | What each chip needs: register access, start-up code, thread switching, bootloader, and the [Bluetooth radio](ports/esp32/radio/ORIGIN.md) |
| `targets/` | Supported chips and modules: processor, flash size, minimum revision |
| `boards/` | Supported boards: the wiring around one target, in [this format](docs/board-files.md) |
| `tools/` | Programs for your computer: the `auris` command, the checks of board files, the C compiler for packages, and the image packer |
| `drivers/` | Drivers for buttons, lights, a distance sensor and a voltage. They work on any chip |
| `examples/` | Example and test programs that run on a board, and an example of a package with a [driver in C](docs/c-drivers.md) |
| `scripts/` | Setup, checks, benchmarks, running an example, and the install scripts and release of `auris` |
| `npm/` | The npm package that starts `auris` |
| `benchmarks/` | Stored measurements, with build ID and settings |
| `apps/docs/` | The [documentation site](apps/docs/README.md). To read it: `cd apps/docs && bun install && bun run dev` |
| `docs/` | The [roadmap](docs/roadmap.md) as a checklist, board files, [packages](docs/packages.md), [power](docs/power.md), the wiring of the test bench, the build report, how branches work, how a [release](docs/releasing.md) is made, how every computer makes the [same image](docs/same-image.md), and the memory of the ESP32 |
| `proposals/` | Plans that are not built yet |
| `brand/` | Logo, icons, color tokens and guidelines: a v1.0 proposal, not yet approved |

```bash
scripts/setup.sh                                      # install the pinned toolchains (Apple silicon Mac)
scripts/check.sh                                      # test here and build for every target
scripts/run.sh hello 10                               # run an example; overwrites the first 1 MiB of the ESP32
scripts/run.sh kernel-test 60 "kernel tests done"     # test the kernel on the board
scripts/run.sh chip-test 30 "chip tests done"         # test timer, interrupts, pins and random numbers on the board
scripts/run.sh board-test 20 "board tests done"        # test the pins, bus and ADC of a generated board module
scripts/run.sh onboard 120 "onboard: button ok"        # the button and the light on the board; you press BOOT
scripts/run.sh power 20 "power ready"                 # battery or mains, and whether there is enough
scripts/run.sh bench 120 "bench: ok"                  # the test bench: buttons, lights, distance and voltage
HOST=chip_test.py scripts/run.sh chip-test 120        # also serial input, and the clock against your computer's
scripts/run.sh bus-test 60 "bus tests done"           # test I2C and the ADC, with nothing wired to the board
scripts/run.sh callback-test 30 "callback-test: ok"   # test what the radio driver does for the closed library
scripts/run.sh c-driver-test 20 "c driver tests done" # test a driver in C with a simulated sensor
scripts/run.sh async-test 60 "async-test: ok"         # test async tasks, and the Bluetooth host without the radio
scripts/run.sh radio-start 60 "radio-start: ok"       # start the Bluetooth controller
scripts/run.sh bluetooth 7200 "bluetooth: ok"         # a device for a phone; ends after 1 hour of one connection
scripts/benchmark.sh                                  # measure the kernel and store the results
scripts/stress.sh minute                              # stress the kernel for a minute, then test the test
scripts/stress.sh 86400                               # the same for 24 hours; the board is taken all that time
scripts/same_image_test.sh                            # build twice in unlike folders, and compare the images
scripts/setup.sh emulator                             # optional: get Espressif's emulator
scripts/emulator.sh kernel-test 60 "kernel tests done"  # run an example there, without a board
```

The test commands fail if the board reports a failure. Some tests also erase flash above the first
1 MiB: `kernel-test` and `bus-test` 4 KiB at `0x1E0000`, `crash-test` the crash records from
`0x1F0000`, and `chip-test` the last 4 KiB, at `0x3FF000`.

A result of `stress.sh` is pass, fail or inconclusive. If the board lost power or its output did
not reach the computer, it is inconclusive, and the run has to be repeated. In the emulator, a
test that cannot work there prints `skip` with the reason, and is never counted as passed. A
result from there says nothing about the hardware.

**Bluetooth** works in the `bluetooth` example: an iPhone has paired with it and stayed connected for
[an hour](benchmarks/bluetooth-hour-iphone-227fd1c.txt).
[This page](apps/docs/content/docs/connect/first-connection.md) shows how to try it. The `auris` package
has no Bluetooth for your program yet. Images with the radio hold Espressif's closed libraries, and
[a list](ports/esp32/radio/ORIGIN.md) says which, and what is still open about their licences.

To start a project of your own, in a folder outside this one:

```bash
cargo build -p auris-cli                              # here; makes target/debug/auris
<this folder>/target/debug/auris setup                # what is missing for the ESP32, and asks before it installs
<this folder>/target/debug/auris new                  # asks for name, profile and board
cd device && <this folder>/target/debug/auris flash --monitor
```

Previews of the command, for macOS, Linux and Windows, are on the [releases page](https://github.com/knoxpo/auris-micro-os/releases).
If it is empty, building it here is the only way. [Installing](docs/install.md) describes both, and
what a preview means.

`auris` alone shows a list of what you can do in the folder. In a terminal it asks for what is
missing, and then shows the same command without questions, such as
`auris new device --profile micro --board esp32-devkit-v1 --os-path <this folder>`. It never asks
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
`auris setup` installs what is missing, and `auris setup --dry-run` only shows it.

macOS on Apple silicon is the only system where all this was tried. On Linux and on Windows x64,
`setup`, `new`, `build` and `doctor` work on GitHub's computers. Nobody has used a board there yet, and on
Windows `flash`, `monitor` and the questions have not been tried at all.

`auris build` only compiles the program and the bootloader, checks both, and writes
`target/auris/flash.bin`. Its [report](docs/build-report.md) shows what takes flash and memory, and
why it is there. A program over a limit fails with exit code 4. It finds the ESP32 compiler and linker by itself. Do the first build
without `--locked`: it adds the project itself to `Cargo.lock` and drops the packages that it
does not use. The versions stay the same, and later builds can use `--locked`.

After an update of this folder, build the `auris` command again.

If there is more than one USB serial adapter, `auris` asks for the board's port. In scripts, choose it with `--port` or
`AURIS_PORT` for the `auris` command, and with `PORT` for the scripts. Where several people or
agents share the board, put `<this folder>/scripts/board.sh` in front of `auris flash` and
`auris monitor`, so that they [take turns](docs/branches.md#sharing-the-test-board).

## Licence

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. Parts from other projects keep their own licences, which are named next to them.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the
work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any
additional terms or conditions.
