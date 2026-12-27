# Proposal: Nano and Lite beside Micro

Status: proposed on 27 December 2026. Nothing here is built yet.

Micro waits for its Bluetooth tests. Nano and Lite have no radio, and the parts that they need
from phases 0, 1 and 3 work on the ESP32 already. So they can go ahead beside Micro. The PRD has
Micro as the only profile of version 0.1. If this is agreed, that changes.

## What they are

| | Nano | Lite | Micro, to compare |
|---|---|---|---|
| Flash | 256 KiB | 512 KiB or 1 MiB | 2 MiB |
| For | One job, such as a switch or a sensor | A controller or a meter | A device with an app |
| Kernel, crash records, board files, drivers | Yes | Yes | Yes |
| Program slots | One or two, see question 1 | Two, with a trial and the way back | Two |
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

| | Lite, 1 MiB | Lite, 512 KiB | Nano, two slots | Nano, one slot |
|---|---|---|---|---|
| Bootloader, 52 KiB | `0x01000` | `0x01000` | `0x01000` | `0x01000` |
| Slot choice, 8 KiB | `0x0E000` | `0x0E000` | `0x0E000` | not used |
| Slot A | `0x10000`, 448 KiB | `0x10000`, 192 KiB | `0x10000`, 64 KiB | `0x10000`, 192 KiB |
| Slot B | `0x80000`, 448 KiB | `0x40000`, 192 KiB | `0x20000`, 64 KiB | none |
| Settings, crash records, update progress | `0xF0000`, 64 KiB | `0x70000`, 64 KiB | `0x30000`, 64 KiB | in the first 64 KiB or the last page, open |
| Largest program | 444 KiB | 188 KiB | 60 KiB | up to 188 KiB |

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

**N2. Nano runs.** As L2, in the layout chosen in question 1.

**N3. Preview.** The install page and the site say that Nano and Lite work, and what they lack.

L1, L2 and N1 do not need phase 4 and can start now. L1 changes files that phase 4 also changes, so
it goes in after the flash driver.

## What the tests cannot show

There is one board, and it has 4 MiB of flash. The tests keep to the first 256 KiB, 512 KiB or
1 MiB of it and check that nothing else is written. That proves the layout, not a chip with less
flash. The wired parts and the 24-hour run are open for Nano and Lite as they are for Micro.

## Questions

1. **Nano: one slot or two?** With two, a bad update goes back by itself, but a program has at most
   60 KiB. `hello` without filler takes 42 KiB of that, and the check of a signature about 40 KiB
   more, so signed updates do not fit. With one, there is room for both, but a failed update has to
   be repaired with a cable. Proposed: one slot, because Nano is updated by cable anyway.
2. **Order.** Proposed: Lite first, because everything in it exists or is being built. Then Nano.
3. **Release.** Proposed: a preview of both once L2 and N2 pass, before version 0.1 of Micro.
