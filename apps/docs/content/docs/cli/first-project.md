---
description: What auris new puts into a project, and which files you change.
branch: main
code: [tools/cli/src/new.rs, tools/cli/src/project.rs, tools/cli/template/Cargo.toml.in]
---

# A project and its files

```bash
auris new
```

In a terminal, this asks for the name, the profile and the board. The same without questions:

```bash
auris new device --profile micro --target esp32-wroom-32 --os-path <the repository>
```

```text
Created device
  profile  micro
  target   esp32-wroom-32
  board    boards/device.toml
Next: cd device && auris build
```

| File | What it is |
|---|---|
| `src/main.rs` | Your program. At first, [hello](../sdk/hello.md) |
| `auris.toml` | The profile, its flash size if it has several, and which board file to use |
| `boards/device.toml` | The [board file](../boards/board-files.md): its name and target, and later your wiring. With `--board`, it has the name of that board |
| `Cargo.toml` | The dependency on `auris`, and the settings of the compiler |
| `Cargo.lock` | The exact versions that Auris was tested with |
| `build.rs` | Tells the linker which script to use |
| `.cargo/config.toml` | Builds for the ESP32 by default |
| `rust-toolchain.toml` | Names the [version of the ESP32 compiler](tools.md), with its GCC |
| `.gitignore` | Leaves out `target` |

You change `src/main.rs`, the board file when you connect something, and `Cargo.toml` when you add a package. Commit all of them, `Cargo.lock` too.

## The daily round

```bash
cd device
auris flash --monitor
```

This builds, writes to the board and shows the output. Press Ctrl-C to stop, change the program, and run it again.

## The version

The bootloader shows the version from `Cargo.toml` at each start. It has three numbers, such as `0.1.0`.
