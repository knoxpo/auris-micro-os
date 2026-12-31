---
description: Find out what is wrong with the tools, the project or the board, and how to fix it.
branch: main
code: [tools/cli/src/doctor.rs, tools/cli/src/toolchain.rs]
---

# auris doctor

```bash
auris doctor
```

Checks the programs that Auris needs. Every problem comes with its fix. It installs and changes nothing, and works outside a project too. [`auris setup`](setup.md) installs what is missing.

```text
ok       rustup
ok       Rust              1.100.1
ok       ESP32 compiler    1.100.0.0, from the Auris release
ok       ESP32 linker      GCC 16.1.0_20260609
ok       espflash          4.7.0, from the Auris release
ok       C linker
ok       project settings  profile micro, target esp32-wroom-32
ok       plain Cargo       uses the same compiler
ok       Auris source
ok       Auris release     git+https://github.com/knoxpo/auris-micro-os?tag=v0.1.0-preview.1
USB adapters: /dev/cu.usbserial-0001. No board was contacted. To check one, which restarts it, add --port
No problems found
```

| Check | Looks at |
|---|---|
| rustup, Rust, ESP32 compiler, ESP32 linker, espflash, C linker | That each is there, and the exact version of Rust, the compiler, its GCC and espflash. For the last three, also [who chose them](tools.md#who-decides) |
| project settings | `auris.toml` and the board file. Only inside a project |
| plain Cargo | Whether Cargo without `auris`, and so an editor, takes the same compiler. If not, it is only a note. Only inside a project |
| Auris source | Whether Cargo gets the Auris that the project names. This can use the network. Only inside a project |
| Auris release | Whether this command fits that Auris. Only inside a project |

If a check needs another one that failed, it is `skipped` and names what to fix first.

## Check a board

```bash
auris doctor --port /dev/cu.usbserial-0001
```

This also asks the board which chip it has, and restarts it. It checks:

- that the chip is an ESP32
- that its revision is 3.0 or newer
- that its flash has at least 4 MB

## Secrets

Addresses in `Cargo.toml` can hold names, passwords and tokens. `doctor` hides them in its output. It hides too much rather than too little.
