<picture>
  <source media="(prefers-color-scheme: dark)" srcset="brand/logos/auris-micro-os-dark.svg">
  <img src="brand/logos/auris-micro-os-light.svg" alt="Auris Micro OS" width="220">
</picture>

# Auris Micro OS

A small real-time operating system in Rust, with its own kernel and bootloader. The first
supported chip is the ESP32, revision 3.0 or newer.

**Where the project stands:** see the [roadmap](docs/roadmap.md).

| Folder | Contents |
|---|---|
| `crates/` | The operating system, independent of the processor: the `auris` package that programs use, kernel, boot logic, crash records |
| `ports/` | What each chip needs: register access, start-up code, thread switching, bootloader. Radio is not implemented yet |
| `targets/` | Supported chips and modules: processor, flash size, minimum revision |
| `boards/` | Supported boards: the wiring around one target |
| `tools/` | Programs for your computer: the `auris` command and the image packer |
| `examples/` | Example and test programs that run on a board |
| `scripts/` | Setup, checks, benchmarks, and running an example |
| `benchmarks/` | Stored measurements, with build ID and settings |
| `docs/` | The roadmap as a checklist, how branches work, and the memory of the ESP32 |
| `proposals/` | Plans that are not built yet |
| `brand/` | Logo, icons, color tokens and guidelines: a v1.0 proposal, not yet approved |

```bash
scripts/setup.sh                                      # install the pinned toolchains (Apple silicon Mac)
scripts/check.sh                                      # test here and build for every target
scripts/run.sh hello 10                               # run an example; overwrites the first 1 MiB of the ESP32
scripts/run.sh kernel-test 30 "kernel tests done"     # test the kernel on the board
scripts/benchmark.sh                                  # measure the kernel and store the results
```

To start a project of your own, in a folder outside this one:

```bash
cargo build -p auris-cli                              # here; makes target/debug/auris
<this folder>/target/debug/auris new device --profile micro --target esp32-wroom-32 --os-path <this folder>
cd device && <this folder>/target/debug/auris build
```

`auris build` compiles the program and the bootloader, checks both, and writes
`target/auris/flash.bin`. It finds the ESP32 compiler and linker by itself. Do the first build
without `--locked`: it adds the project itself to `Cargo.lock` and drops the packages that it
does not use. The versions stay the same, and later builds can use `--locked`.

There is no command yet that writes to a board. Until there is, do it from this folder. This
overwrites the first 1 MiB of the ESP32. Keep the build in the same line: if Cargo cannot read
the project, the `flash.bin` of the last build stays, and it would be written instead.

```bash
(cd <your project> && <this folder>/target/debug/auris build) &&
  scripts/flash.sh 0 <your project>/target/auris/flash.bin && scripts/listen.sh 10
```

After an update of this folder, build the `auris` command again.

Set `PORT` to the board's serial port if there is more than one.
