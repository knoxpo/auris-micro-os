# Auris Micro OS

A small real-time operating system in Rust, with its own kernel and bootloader. The first
supported chip is the ESP32, revision 3.0 or newer.

| Folder | Contents |
|---|---|
| `crates/` | The operating system, independent of the processor: kernel, boot logic, crash records |
| `ports/` | What each chip needs: register access, thread switching, bootloader. Radio is not implemented yet |
| `boards/` | Descriptions of supported boards |
| `tools/` | Programs for your computer, such as the image packer |
| `examples/` | Example and test programs that run on a board |
| `scripts/` | Setup, checks, and running an example |

```bash
scripts/setup.sh                                      # install the pinned toolchains (Apple silicon Mac)
scripts/check.sh                                      # test here and build for every target
scripts/run.sh kernel-test 30 "kernel tests done"     # run an example; overwrites the first 1 MiB of the ESP32
```

Set `PORT` to the board's serial port if there is more than one.
