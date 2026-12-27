---
description: Install the ESP32 compiler and the tools that auris needs, after it has shown what is missing.
branch: main
code: [tools/cli/src/setup.rs, tools/cli/src/toolchain.rs, scripts/versions.env]
---

# auris setup

```bash
auris setup
```

Installs what `build` and `flash` need: rustup if you have none, Espressif's Rust compiler with its linker, and espflash. While you build `auris` from the repository, it also installs the Rust version that the repository uses.

It shows what is missing, how big it is and where it comes from, and installs nothing without a yes. Everything goes into your home folder, and no password is needed. You can run it again at any time.

| Option | Meaning |
|---|---|
| `--dry-run` | Only shows what would be installed |
| `--yes` | Installs without asking |
| `--json` | Prints the result as JSON, and never asks |

If everything is there, `auris setup --dry-run` prints this:

```text
Auris needs these on this computer:

  rustup                     already there
  Rust 1.100.1               already there
  ESP32 compiler 1.100.0.0   already there
  espflash 4.7.0             already there
This was only the plan. Nothing was installed
```

## What to know

- The ESP32 compiler is the largest part: 289 MB to download, and 1.4 GB on the disk.
- Espressif's installer `espup` downloads that compiler. It trusts the address and compares no checksum. The files that `auris` downloads itself are compared with checksums.
- If you have another toolchain named `esp`, it is replaced. The plan says so first.
- If something can only be installed by hand, such as a C linker, the command names it and stops.

## Computers

| System | State |
|---|---|
| macOS on Apple silicon | Works |
| Linux on x64 and arm64, Windows on x64 | Works on GitHub's computers. Nobody has used a board there yet |
| macOS on Intel | Not possible. Espressif has no such compiler in the version that Auris uses |
| Windows on ARM | Not supported yet |
