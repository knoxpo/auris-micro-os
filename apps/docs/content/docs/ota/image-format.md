---
description: The program, its record and the slot choice, byte by byte.
branch: main
code:
  - crates/boot/src/record.rs
  - ports/esp32/chip/src/image.rs
  - tools/pack/src/lib.rs
  - tools/pack/src/main.rs
---

# Image format

All numbers are little-endian.

## The program

A slot starts with the program in the usual format of the ESP32: a header of 24 bytes, then segments of address, length and data. The bootloader refuses a segment that would go to memory that a program may not use.

## The image record

It is in the last sector of the slot, and is written after the program.

| Bytes | Holds |
|---|---|
| 0 to 3 | `AUIM` |
| 4 to 7 | Format, 1 |
| 8 to 11 | Target: `ES32` for `micro` on the ESP32, `EL1M` and `EL5K` for `lite` with 1 MB and 512 KB, `EN25` for `nano` |
| 12 to 15 | Length of the program, a multiple of 4 |
| 16 to 21 | Version: major, minor and patch, 2 bytes each |
| 22 to 23 | Reserved, zero |
| 24 to 55 | SHA-256 of the program |
| 56 to 59 | CRC-32 of the 56 bytes before |

## The slot choice

There are two of these, in one sector each. `nano` has none. The one with the higher number is newer.

| Bytes | Holds |
|---|---|
| 0 to 3 | `AUSE` |
| 4 to 7 | Format, 1 |
| 8 to 11 | Number of this choice. It may wrap |
| 12 to 15 | Slot, 0 for A and 1 for B |
| 16 to 19 | CRC-32 of the 16 bytes before |
| 20 to 23 | Tried |
| 24 to 27 | Confirmed |
| 28 to 31 | Rejected |

The last three are not set while all their bits are 1, as after an erase. Writing zeros sets them. After a power cut in the middle, "tried" and "confirmed" count only if they are complete, but any trace of "rejected" counts.

## Make and check the files

`auris build` makes everything that a project needs. For tests, `auris-pack` works on single files. It never touches a device. It is not part of a release, so this is for work [in the repository](../contributing/setup.md):

```bash
cargo run -p auris-pack -- record micro app.bin 1.2.3 record.bin
cargo run -p auris-pack -- select b 1 select.bin
cargo run -p auris-pack -- check micro first.img
```

`micro` is the flash layout. The others are `lite-1m`, `lite-512k` and `nano`.

`check` runs the bootloader's own code on a file. It shows the number of the bootloader in it, and what the next three resets would start if nothing confirms itself. The file must reach at least to the end of slot B, so the `flash.bin` of `auris build` is too short for it. `scripts/image.sh` makes a longer one. `nano` has no slot B, so its `flash.bin` is long enough.
