# Proposal: Nano and Lite beside Micro

Status: agreed on 27 December 2026: Lite first, then Nano with one slot. L1 and L2 are
built, and were tested on the computer and in the emulator. They have not run on the ESP32 yet, so
neither step is done.

Micro waits for its Bluetooth tests. Nano and Lite have no radio, and the parts that they need
from phases 0, 1 and 3 work on the ESP32 already. So they can go ahead beside Micro. The PRD has
Micro as the only profile of version 0.1. This changes that.

## What they are

| | Nano | Lite | Micro, to compare |
|---|---|---|---|
| Flash | 256 KiB | 512 KiB or 1 MiB | 2 MiB |
| For | One job, such as a switch or a sensor | A controller or a meter | A device with an app |
| Kernel, crash records, board files, drivers | Yes | Yes | Yes |
| Program slots | One | Two, with a trial and the way back | Two |
| Settings that last | Few | Yes | Yes |
| Updates by cable | Yes | Yes, signed | Yes, signed |
| Bluetooth | No | No | Yes |

## What was measured

On the ESP32, at commit `e364a7f`, built at opt-level `s`:

| | In flash | Real content |
|---|---|---|
| Bootloader | 22.0 KiB | 22.0 KiB |
| `hello` | 80.2 KiB | 42.0 KiB |
| `buttons` | 79.8 KiB | 42.1 KiB |
| `bench`, with all drivers | 89.6 KiB | 65.2 KiB |
| `signature-test` | 120.3 KiB | 81.9 KiB |

The rest is filler. The chip shows flash to a program in pages of 64 KiB, and constants and code
each start in a page of their own. It should work to show the same page twice, once for constants
and once for code. Our own bootloader and tools can do that, but it is not proven on the chip.

32 KiB is out of reach for Nano on this chip: the bootloader alone takes 22 KiB. That needs a chip
that runs programs straight from flash, so it waits for a second port.

## Flash layouts

Slots start at a multiple of 64 KiB, because of the pages. These fit exactly:

| | Lite, 1 MiB | Lite, 512 KiB | Nano, two slots, not chosen | Nano, one slot |
|---|---|---|---|---|
| Bootloader, 52 KiB | `0x01000` | `0x01000` | `0x01000` | `0x01000` |
| Slot choice, 8 KiB | `0x0E000` | `0x0E000` | `0x0E000` | not used |
| Slot A | `0x10000`, 448 KiB | `0x10000`, 192 KiB | `0x10000`, 64 KiB | `0x10000`, 192 KiB |
| Slot B | `0x80000`, 448 KiB | `0x40000`, 192 KiB | `0x20000`, 64 KiB | none |
| Settings, crash records, update progress, factory data | `0xF0000`, 64 KiB | `0x70000`, 64 KiB | `0x30000`, 64 KiB | in the first 64 KiB or the last page, open |
| Largest program | 444 KiB | 188 KiB | 60 KiB | up to 188 KiB |

The last 64 KiB of Lite are split the same way in both sizes:

| | Lite, 1 MiB | Lite, 512 KiB | Sectors | Why so many |
|---|---|---|---|---|
| Settings | `0xF0000` | `0x70000` | 8 | The storage of phase 4 takes an even number from two up. Six for settings and two for keys would fit |
| Crash records | `0xF8000` | `0x78000` | 4 | One record in each. `crash-test` leaves up to four |
| Update progress | `0xFC000` | `0x7C000` | 2 | One can be erased while the other is valid |
| Factory data | `0xFE000` | `0x7E000` | 2 | Serial number, secret and calibration, with a spare copy |

Settings and update progress were sized by reading the code of phase 4, not by running it here. The
split can still change until the first release.

### How a build gets its layout

All layouts are in `ports/esp32/chip/src/layout.rs`. The bootloader, the start-up, crash records and
the tools take every address from there. A test checks that the parts do not overlap, start and end
with a sector, and end with the profile.

- **Choice:** the features `lite-1m` and `lite-512k` of the chip package. Without one, it is Micro, so
  its build did not change. Cargo gives packages with other features other names, so builds for
  several layouts can share a folder. Both features together do not compile.
- **Projects:** `auris build` sets the feature from `auris.toml`. If a `Cargo.toml` asks for another
  one, the build is refused.
- **Size:** `flash_size = "1MB"` or `"512KB"` in `auris.toml`, written as in the target file. It is not
  in the target file, because that says what the chip has, and a project may use less. Lite has no
  default there, because a changed default would move the settings of finished devices.
- **Mark:** each layout has its own target in the image record: `ES32`, `EL1M` and `EL5K`. So a
  bootloader never starts a program of another layout.

### From one layout to another

`auris flash` writes slot A first, and then the bootloader with an empty slot choice. After both, the
new program starts, whatever was there before. Old records of images, slots and crashes at other
places have a mark or a checksum that does not fit. Tests on the computer go every way between the
three layouts, also with an update in slot B, with crash records, and with a cable that comes off
between the two writes. Then the old bootloader starts a whole program of its own layout, or none.

Lite's slots lie over Micro's places for radio calibration and factory data. So a board with real
factory data must not change from Micro to Lite. No board has any yet.

### Flash size on the chip

The image header and the bootloader both say how large the flash is. For Lite, the bootloader says
the size of the profile, also on a chip with 4 MiB. Then the ROM and the flash driver refuse
everything behind it. Micro still says 4 MiB, as before. The header says 1 MiB for both sizes of
Lite, because the format has no smaller number for the ESP32. The ROM only uses it to load the
bootloader from the first 64 KiB. This is right for a chip of 1 MiB too, but none was tried.

## Steps

Each step ends with a test that was seen to pass on the ESP32.

**L1. One layout for each profile.** The layout is one constant today, used by the bootloader, the
chip package, the start-up and the tools. It becomes a part of the profile, and crash records move
with it. Done when: Micro gives the same image as before, byte for byte, and no file but the
profile names an address.

**L2. Lite runs.** `auris new --profile lite`, `build`, `flash` and `monitor`, for both sizes.
Done when: `kernel-test`, `start-test`, `crash-test` and `board-test` pass in the Lite layout, a
failed update goes back, a program that is too large is refused, and the end of the flash is never
written.

**L3. Lite keeps settings and takes signed updates by cable.** This uses the storage and the update
of phase 4 as they are. Done when: the power-cut tests of phase 4 pass in the Lite layout.

**N1. Smaller programs.** Remove the filler. Done when: `hello` takes less than 50 KiB, and starts
100 times in a row on the ESP32. This helps Micro and Lite too.

**N2. Nano runs.** As L2, in the layout with one slot.

**N3. Preview.** The install page and the site say that Nano and Lite work, and what they lack.

L1, L2 and N1 do not need phase 4 and can start now. L1 changes files that phase 4 also changes, so
it goes in after the flash driver.

## What the tests cannot show

There is one board, and it has 4 MiB of flash. The tests keep to the first 256 KiB, 512 KiB or
1 MiB of it and check that nothing else is written. That proves the layout, not a chip with less
flash. The wired parts and the 24-hour run are open for Nano and Lite as they are for Micro.

## Decided on 27 December 2026

1. **Nano has one slot.** With two, a program has at most 60 KiB. `hello` without filler takes 42 KiB
   of that, and the check of a signature about 40 KiB more, so signed updates do not fit. With one,
   there is room for both, but a failed update has to be repaired with a cable.
2. **Lite comes first**, then Nano.

Still open: a preview release of both, once L2 and N2 pass. Publishing needs its own yes.
