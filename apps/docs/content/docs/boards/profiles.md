---
description: Five budgets for the flash, one family, and how far each one is.
branch: main
code: [brand/README.md, brand/tokens/auris.tokens.json, tools/cli/src/new.rs]
---

# Profiles

A profile is a budget for the whole flash of a device. All profiles are the same system, for hardware of different sizes. They are not separate operating systems.

::demo profiles The five profiles. Micro, Lite and Nano work on the ESP32. The others are planned.

| Name | ID in `auris.toml` | Budget for the whole flash | State |
|---|---|---|---|
| Auris Nano | `nano` | 32 to 256 KiB | Works on the ESP32, only with 256 KiB |
| Auris Lite | `lite` | 512 KiB to 1 MiB | Works on the ESP32 in both sizes |
| **Auris Micro** | `micro` | 2 MiB | Works |
| Auris Micro Plus | `micro-plus` | 4 to 16 MiB | Planned |
| Auris Edge | `edge` | 32 MiB or more | Planned |

The sizes of Micro Plus and Edge are goals for a design. The tests of Nano and Lite ran on a board with 4 MB of flash, limited to the size of the profile. A chip with less was never tried.

## What you can use

```bash
auris new device --profile micro --target esp32-wroom-32 --os-path <the repository>
```

`auris new` and `auris build` accept `micro`, `lite` and `nano`. The others are refused with a message.

The first target has a module with 4 MB of flash. Auris uses the first 2 MiB of it, and leaves [the rest](espressif/esp32-devkit-v1/memory.md) alone. The program itself may take 704 KiB.

## Lite

```bash
auris new device --profile lite --flash-size 512KB --target esp32-wroom-32 --os-path <the repository>
```

Lite comes in two sizes, and `auris.toml` says which:

```toml
[app]
profile = "lite"
flash_size = "512KB"
board = "boards/device.toml"
```

| | `1MB` | `512KB` |
|---|---|---|
| Largest program | 444 KiB | 188 KiB |
| Bootloader, at most 48 KiB | `0x001000` | `0x001000` |
| Slot choice, two sectors | `0x00E000` | `0x00E000` |
| Slot A | `0x010000` | `0x010000` |
| Slot B | `0x080000` | `0x040000` |
| [Settings and pairing keys](../../../../../docs/storage.md), 32 KiB | `0x0F0000` | `0x070000` |
| Crash records, 16 KiB | `0x0F8000` | `0x078000` |
| The progress of an [update](../ota/updates.md), 8 KiB | `0x0FC000` | `0x07C000` |
| Set aside for factory data, 8 KiB | `0x0FE000` | `0x07E000` |
| End | `0x100000` | `0x080000` |

Lite has no place for radio data. The size may be smaller than the flash of the target, but not larger. Auris then writes nothing behind it.

Lite passed its first tests on the ESP32 in both sizes. The store for settings and the signed update pass there too, also after 12 resets in the middle of the test in each size. [Updates over the cable](../ota/cable.md) work in both sizes. With 188 KiB for a program, there is room for both: `ota-test`, which checks and also makes signatures, takes 112 KiB. Our only board has 4 MB of flash, so a chip with less was never tried.

## Nano

```bash
auris new device --profile nano --target esp32-wroom-32 --os-path <the repository>
```

Nano takes 256 KiB. The smaller sizes of the budget are refused, because there is no layout for them. On the ESP32, 32 KiB is out of reach: the bootloader alone takes 27 KiB.

| | `256KB` |
|---|---|
| Largest program | 188 KiB |
| Bootloader, at most 32 KiB | `0x001000` |
| Settings, 8 KiB, without pairing keys | `0x00A000` |
| Crash records, 8 KiB | `0x00C000` |
| Set aside for factory data, 8 KiB | `0x00E000` |
| The only slot | `0x010000` |
| End | `0x040000` |

Know what it lacks before you choose it:

- **No second slot.** A new program replaces the old one. If the cable comes off in between, the board starts nothing until the next [`auris flash`](../cli/flash.md).
- **No [trial](../ota/trial.md).** A new version that does not work stays.
- **No watchdog of the system once the program runs,** unless the program has a [supervisor](../sdk/supervisor.md). Without one, nothing restarts it if it hangs.
- **No updates by the program itself.** `auris-ota` refuses each one before it reads or writes flash. Use a cable.
- **Less room for settings**, about 3 KiB, and none for pairing keys.
- **Two crash records**, and no radio data.

Nano passed its first tests on the ESP32. The store for settings passes there too. The board has 4 MB of flash, so a chip with only 256 KB was never tried.
