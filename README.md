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
| `ports/` | What each chip needs: register access, thread switching, program start, bootloader. Radio is not implemented yet |
| `boards/` | Descriptions of supported boards |
| `tools/` | Programs for your computer, such as the image packer |
| `examples/` | Example and test programs that run on a board |
| `scripts/` | Setup, checks, benchmarks, and running an example |
| `benchmarks/` | Stored measurements, with build ID and settings |
| `docs/` | The roadmap as a checklist, and how branches work |
| `proposals/` | Plans that are not built yet |
| `brand/` | Logo, icons, color tokens and guidelines: a v1.0 proposal, not yet approved |

```bash
scripts/setup.sh                                      # install the pinned toolchains (Apple silicon Mac)
scripts/check.sh                                      # test here and build for every target
scripts/run.sh hello 10                               # run an example; overwrites the first 1 MiB of the ESP32
scripts/run.sh kernel-test 30 "kernel tests done"     # test the kernel on the board
scripts/benchmark.sh                                  # measure the kernel and store the results
```

Set `PORT` to the board's serial port if there is more than one.
