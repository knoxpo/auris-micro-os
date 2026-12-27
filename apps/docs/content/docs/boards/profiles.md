---
description: Five planned budgets for the flash, one family, and the one that works today.
branch: main
code: [brand/README.md, brand/tokens/auris.tokens.json, tools/cli/src/new.rs]
---

# Profiles

A profile is a budget for the whole flash of a device. All profiles are the same system, for hardware of different sizes. They are not separate operating systems.

::demo profiles The five profiles. Micro is the first target. The others are on the roadmap, and nothing runs on them yet.

| Name | ID in `auris.toml` | Planned budget for the whole flash | State |
|---|---|---|---|
| Auris Nano | `nano` | 32 to 256 KiB | Roadmap |
| Auris Lite | `lite` | 512 KiB to 1 MiB | Roadmap |
| **Auris Micro** | `micro` | 2 MiB | First target |
| Auris Micro Plus | `micro-plus` | 4 to 16 MiB | Roadmap |
| Auris Edge | `edge` | 32 MiB or more | Roadmap |

These sizes are goals for a design, not measured sizes of a firmware.

## What you can use

```bash
auris new device --profile micro --target esp32-wroom-32 --os-path <the repository>
```

`micro` is the only profile that `auris new` and `auris build` accept. The others are refused with a message.

The first target has a module with 4 MB of flash. Auris uses the first 2 MiB of it, and leaves [the rest](espressif/esp32-devkit-v1/memory.md) alone. The program itself may take 704 KiB.
