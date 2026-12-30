---
description: How much flash and memory a program takes, what is in it and why, as text and as JSON.
branch: phase/5-packages-and-power
code: [docs/build-report.md, tools/cli/src/report.rs, tools/cli/src/program.rs]
---

# Build report

`auris build` measures the finished program and reports what it takes, what is in it and why. With `--json`, the report is in the field `report`. The same JSON is in `target/auris/report.json`. `auris flash` shows only the first lines.

## Budgets

| Budget | Limit |
|---|---|
| Program, as it is in flash | 704 KiB for `micro`. [Lite](../boards/profiles.md#lite) and [Nano](../boards/profiles.md#nano) have less |
| Bootloader | 48 KiB |
| Main data RAM: data and thread stacks | 120 KiB. The region has 128 KiB, and the main stack needs at least 8 KiB |
| Upper data RAM: large buffers | 98,768 bytes |
| Instruction RAM | 127 KiB, after 1 KiB for the vectors |
| RTC memory | 8 KiB |
| Data that is [kept in deep sleep](../sdk/sleep.md#data-that-stays), if there is any | 4 KiB, which is a part of the RTC memory |

If one is exceeded, the build ends with exit code 4 and leaves no `flash.bin`. For a program or bootloader that is too big, the report still comes and shows the largest parts. If a memory region overflows, there is only a message, because the linker makes no program that could be measured. In JSON, that message is in `over_budget`.

The parts of a program follow each other in flash without gaps, so every new byte counts. Only headers, checksums and a few bytes for alignment are extra, about 100 bytes in `hello`.

## What it shows

- Each memory region, with stacks, heap, everything else, and what is free
- Every stack and its size
- The ten largest parts in flash, and the ten largest in memory
- Every package, with its size and who asks for it
- The drivers in the board file
- [Optional code](optional-code.md): what is left out, or who asks for it

## JSON

`schema` is 1. It changes if a field goes away or gets another meaning. New fields can come at any time. All sizes are in bytes.

| Field | Holds |
|---|---|
| `schema` | Version of this format |
| `budgets` | `name`, `bytes`, `limit_bytes` and `ok` of each budget |
| `padding_bytes` | Headers and padding in the program |
| `memory` | For each region `name`, `size_bytes`, `used_bytes`, and of those `stack_bytes` and `heap_bytes` |
| `main_stack_bytes` | What is left of the main data RAM, all for the main stack. Not in `used_bytes` |
| `stacks` | `name`, `bytes` and `place` of every other stack |
| `largest_in_flash`, `largest_in_memory` | The ten largest functions, constants and variables |
| `packages` | Everything compiled for the chip, largest first, with sizes, files, features and users |
| `unnamed_flash_bytes` | Flash that belongs to no package |
| `drivers` | `name` of each driver in the board file, and the `devices` that ask for it |
| `optional_code` | For radio, ADC, update and battery: `name`, `compiled`, `found` and `asked_by` |
| `tools` | The compiler and espflash that made the image: `name`, `version`, `gcc`, `chosen_by`, `given_as` (`version`, `path` or `name`), `without_override`, `override` and `tested`. [Who decides](tools.md#who-decides) explains `chosen_by` |
| `shell` | `null` without a [shell](../sdk/shell.md). Otherwise its `kind`, `open`, `signed` or `without-key`, and `built_in_commands`, the groups of commands that the program has besides its own: `look`, `control`, and `time` in a signed release with a clock |

## How it counts

- Auris has no heap yet. So the heap is 0, unless the name of a variable ends in `HEAP`.
- Code belongs to the package of its source file, also if the compiler has put it inside a function of another package. The debug information tells that. It never reaches the board.
- A stack is a variable of the type `Stack<N>`, or one with a name that ends in `STACK` or `STACKS`.
- The library and the program of the project count together, and so do two versions of one package.
