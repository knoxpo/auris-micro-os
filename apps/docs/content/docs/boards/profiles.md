---
description: Five budgets for the flash, one family, and how far each one is.
branch: main
code: [brand/README.md, brand/tokens/auris.tokens.json, tools/cli/src/new.rs]
---

# Profiles

A profile is a budget for the whole flash of a device. All profiles are the same system, for hardware of different sizes. They are not separate operating systems.

::demo profiles The five profiles. Micro works today. Nano and Lite passed their tests on the ESP32, and cannot be used from the main version yet. The others are planned.

| Name | ID in `auris.toml` | Budget for the whole flash | State |
|---|---|---|---|
| Auris Nano | `nano` | 32 to 256 KiB | Tested on the ESP32 with 256 KiB, not in `main` yet |
| Auris Lite | `lite` | 512 KiB to 1 MiB | Tested on the ESP32 in both sizes, not in `main` yet |
| **Auris Micro** | `micro` | 2 MiB | Works |
| Auris Micro Plus | `micro-plus` | 4 to 16 MiB | Planned |
| Auris Edge | `edge` | 32 MiB or more | Planned |

The sizes of Micro Plus and Edge are goals for a design. The tests of Nano and Lite ran on a board with 4 MB of flash, limited to the size of the profile. A chip with less was never tried.

## What you can use

```bash
auris new device --profile micro --target esp32-wroom-32 --os-path <the repository>
```

In `main`, `micro` is the only profile that `auris new` and `auris build` accept. The others are refused with a message, also Nano and Lite until their branch is merged.

The first target has a module with 4 MB of flash. Auris uses the first 2 MiB of it, and leaves [the rest](espressif/esp32-devkit-v1/memory.md) alone. The program itself may take 704 KiB.
