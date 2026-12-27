---
description: Create a project for a target or a known board.
branch: main
code: [tools/cli/src/new.rs, tools/cli/src/main.rs]
---

# auris new

```bash
auris new <name> --profile <ID> --target <ID> --os-path <DIR>
```

Creates a project in a new folder with this name. It checks everything first, so a command that fails writes nothing. The [files](first-project.md) are described on their own page.

| Option | Meaning |
|---|---|
| `--profile <ID>` | The budget for the flash. Only `micro` works. In a terminal, `auris new` asks if you leave it out |
| `--target <ID>` | The chip or module, such as `esp32-wroom-32` |
| `--board <ID>` | A known board, such as `esp32-devkit-v1`. Selects the target as well |
| `--os-path <DIR>` | The copy of the repository that this command was built from. Needed until the first release |
| `--json` | Prints the result as JSON, and never asks |

## Names

A name starts with a letter from a to z, and has only a to z, 0 to 9, `-` and `_`. Names that Rust, Cargo or Windows use are refused. So is a folder that exists already.

## Profiles

```text
Profiles, with their planned budget for the whole flash:
  1  nano        32-256 KiB      planned
  2  lite        512 KiB-1 MiB   planned
  3  micro       2 MiB
  4  micro-plus  4-16 MiB        planned
  5  edge        32 MiB or more  planned
```

A planned profile is refused.
