---
description: Create a project for a target or a known board.
branch: main
code: [tools/cli/src/new.rs, tools/cli/src/main.rs]
---

# auris new

```bash
auris new
```

Creates a project in a new folder. In a terminal, it asks for whatever is missing: the name, the profile and the board. At the end, it shows the same command without questions, such as:

```bash
auris new device --profile micro --board esp32-devkit-v1
```

It checks everything first, so a command that fails writes nothing. The [files](first-project.md) are described on their own page.

| Option | Meaning |
|---|---|
| `--profile <ID>` | The budget for the flash. `nano`, `lite` and `micro` work |
| `--flash-size <SIZE>` | For `lite`: `1MB` or `512KB`. Without it, the largest that the target has. The others have one size |
| `--target <ID>` | The chip or module, such as `esp32-wroom-32` |
| `--board <ID>` | A [known board](../boards/index.md#boards), such as `esp32-devkit-v1`. Selects the target as well |
| `--os-path <DIR>` | Not for an installed command. One that you [built yourself](../contributing/setup.md#build-the-command) needs it in scripts |
| `--json` | Prints the result as JSON, and never asks |

For a driver of your own, there is [`auris driver new`](driver.md).

In a script, nothing is asked. A missing name, profile or target then ends with exit code 2.

`Cargo.toml` has `auris`, and an entry in `[patch]` for [`auris-device`](add.md#one-copy-of-auris-device), so that drivers from a registry use the copy of Auris. A project without such a driver does not notice it.

## Names

A name starts with a letter from a to z, and has only a to z, 0 to 9, `-` and `_`. Names that Rust, Cargo or Windows use are refused. So is a folder that exists already.

## Profiles

```text
Profiles, with their planned budget for the whole flash:
  1  nano        256 KiB
  2  lite        512 KiB-1 MiB
  3  micro       2 MiB
  4  micro-plus  4-16 MiB        planned
  5  edge        32 MiB or more  planned
```

A planned profile is refused.
