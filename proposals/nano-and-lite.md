# Proposal: Nano and Lite beside Micro

Status: agreed on 27 December 2026: Lite first, then Nano with one slot. L1, L2, L3,
N1 and N2 are done, with [these results](../benchmarks/lite-and-nano-esp32.txt)
on the ESP32. The cut write of N2 was a killed `auris flash`. Nobody has pulled the cable yet.
For L3, there are results of [the settings and of writing an update](../benchmarks/lite-updates-esp32.txt),
and of [updates over the cable](../benchmarks/updates-over-cable-esp32.txt). `auris flash` still writes
without a signature.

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
| Settings that last | About 3 KiB | About 9 KiB | About 18 KiB |
| Place for pairing keys | No | Yes | Yes |
| Updates with `auris flash`, not signed | Yes | Yes | Yes |
| Signed updates by cable, with `auris ota` | No | Yes | Yes |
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

The rest was filler. The chip shows flash to a program in pages of 64 KiB, and constants and code
each started in a page of their own.

### Without the filler

Built for Micro with the updates and settings of L3, from the file that goes to flash:

| | Before | Now |
|---|---|---|
| `hello` | 83,184 bytes | 41,024 bytes, 40.1 KiB |
| `buttons` | not measured again | 41,104 bytes |
| `bench`, with all drivers | not measured again | 64,048 bytes |

Now the code follows the constants directly, in the same page of flash. The
[linker script](../ports/esp32/runtime/auris-sections.x) gives the code the address that fits its place
in the file. The page where the constants end is then mapped twice, once for the constants and once for
the code. Nothing else had to change:

- **The image format is the same**, and espflash still writes it. Without a gap to fill, it adds no
  filler. If the constants would end in the first 36 bytes of a page, espflash makes them longer and
  the addresses no longer fit, so the linker script makes them longer first.
- **The bootloader did not change for this.** It always mapped the pages of each part by itself. So an
  older bootloader starts new programs, and a new one starts old programs. `kernel-test` passed both ways
  for Micro in the emulator. If an address does not fit its place in flash, both refuse the program, as before.
- **Alignment:** the constants always start right behind the headers, also if one of them needs a larger
  alignment. Otherwise up to 64 KiB of filler could come back.
- **Addresses in crash records** are still those of the program file, so its debugging symbols fit.
- **What can be seen by accident:** the mapped pages have always shown what is next to a part in the file,
  such as headers and the first content of RAM. Now also the constants can be read as code in that one
  page, and the code as constants. Nobody can write there, and nothing in it is secret.

This ran in the emulator: `kernel-test`, `start-test`, `crash-test`, `flash-test` and `hello`. `start-test`
reads the whole page through both addresses and compares it with flash. It also passed there with 80 KB more
constants and code, so that the shared page is not the first one. Programs whose constants end 8 or 4 bytes
before a page, or 36 or 44 bytes behind its start, started there too, and so did one with 200 KB more
constants, 90 KB more code and 90 KB more data.

**On the ESP32** it works too: `start-test` passed with that check in all four layouts, and `hello` started
100 times in a row in Micro, in [these results](../benchmarks/lite-and-nano-esp32.txt). This makes the 100 starts:

```bash
scripts/run.sh hello 10 "running for 1" && scripts/board.sh bash -c 'for n in $(seq 100); do
  scripts/listen.sh 10 "hello, running for 1" >target/logs/start.log || { cat target/logs/start.log; echo "start $n FAILED"; exit 1; }
done; echo "100 starts, all good"'
```

32 KiB is out of reach for Nano on this chip: its bootloader alone takes 22 KiB. That needs a chip
that runs programs straight from flash, so it waits for a second port.

## Flash layouts

Slots start at a multiple of 64 KiB, because of the pages. These fit exactly:

| | Lite, 1 MiB | Lite, 512 KiB | Nano, two slots, not chosen | Nano, one slot |
|---|---|---|---|---|
| Bootloader, 52 KiB, for Nano 36 KiB | `0x01000` | `0x01000` | `0x01000` | `0x01000` |
| Slot choice, 8 KiB | `0x0E000` | `0x0E000` | `0x0E000` | not used |
| Slot A | `0x10000`, 448 KiB | `0x10000`, 192 KiB | `0x10000`, 64 KiB | `0x10000`, 192 KiB |
| Slot B | `0x80000`, 448 KiB | `0x40000`, 192 KiB | `0x20000`, 64 KiB | none |
| Settings, crash records, update progress, factory data | `0xF0000`, 64 KiB | `0x70000`, 64 KiB | `0x30000`, 64 KiB | `0x0A000`, 24 KiB, without update progress |
| Largest program | 444 KiB | 188 KiB | 60 KiB | 188 KiB |

The last 64 KiB of Lite are split the same way in both sizes:

| | Lite, 1 MiB | Lite, 512 KiB | Sectors | Why so many |
|---|---|---|---|---|
| Settings | `0xF0000` | `0x70000` | 8 | Six for settings and two for pairing keys, half of what Micro has |
| Crash records | `0xF8000` | `0x78000` | 4 | One record in each. `crash-test` leaves up to four |
| Update progress | `0xFC000` | `0x7C000` | 2 | One can be erased while the other is valid |
| Factory data | `0xFE000` | `0x7E000` | 2 | Serial number, secret and calibration, with a spare copy |

The storage and the update of phase 4 run with these sizes, see [L3](#what-l3-showed). The split can still
change until the first release.

Nano has one slot, and everything else is in the first 64 KiB:

| Nano | From | To | Sectors | Why so many |
|---|---|---|---|---|
| Reserved by the chip | `0x00000` | `0x01000` | 1 | The ROM looks for the bootloader behind it |
| Bootloader | `0x01000` | `0x0A000` | 9 | At most 32 KiB, and a sector for a signature. It took 22.1 KiB when this was written, and 27.1 KiB with recovery and crash records, on 28 December 2026. So 4.9 KiB are left, before any secure boot |
| Settings | `0x0A000` | `0x0C000` | 2 | The least that the storage takes. So there is no room for pairing keys, and each call for one is refused |
| Crash records | `0x0C000` | `0x0E000` | 2 | The newest two. A power cut while one is stored cannot lose the one before |
| Factory data | `0x0E000` | `0x10000` | 2 | Serial number, secret and calibration, with a spare copy |
| Slot A | `0x10000` | `0x40000` | 48 | The last one holds the record of the program |

### What Nano lacks

- **No way back.** `auris flash` writes over the only program. If the cable comes off, the board starts
  nothing until the next `auris flash`. It never starts a part of a program, because the record is
  written last and the bootloader checks all of the program.
- **No trial.** A new version that crashes at each start stays. The bootloader does not notice it.
- **No watchdog of the system once the program runs.** The other profiles have one for the first five
  seconds, to end a trial. In Nano it stops before the threads start, so a hang after that is not noticed
  and leaves no crash record. A panic still does.
- **No updates by the program itself**, so there is no place for the progress of one. `auris-ota` answers
  `NoUpdates` before it reads or writes flash. This is checked when the program runs, because the package
  knows no profile. The layout has no place for the progress either, so a program that needs one as a
  constant, such as `ota-test`, does not build.
- **Two crash records** instead of four or 16, and two sectors for settings.
- **No radio**, as in Lite.

The code for trials is not in a Nano program: `hello` takes 36,416 bytes, and 41,024 bytes for Micro. The
bootloader takes 22,608 bytes, and 25,184 bytes for Micro and Lite.

### How a build gets its layout

All layouts are in `ports/esp32/chip/src/layout.rs`. The bootloader, the start-up, crash records, settings,
updates, tests and the tools take every address from there. Micro has 4 KiB of reserved flash for tests. Lite
and Nano have none, so there a test erases the first 4 KiB of the settings instead. A test checks that the parts do not overlap, start and end
with a sector, and end with the profile.

- **Choice:** the features `nano`, `lite-1m` and `lite-512k` of the chip package. Without one, it is Micro, so
  its build did not change. Cargo gives packages with other features other names, so builds for
  several layouts can share a folder. Two of them together do not compile.
- **Projects:** `auris build` sets the feature from `auris.toml`. If a `Cargo.toml` asks for another
  one, the build is refused.
- **Size:** `flash_size = "1MB"` or `"512KB"` in `auris.toml`, written as in the target file. It is not
  in the target file, because that says what the chip has, and a project may use less. Lite has no
  default there, because a changed default would move the settings of finished devices. Nano has only
  `"256KB"`, so it needs no size. Smaller ones are refused.
- **Mark:** each layout has its own target in the image record: `ES32`, `EL1M`, `EL5K` and `EN25`. So a
  bootloader never starts a program of another layout.

### From one layout to another

`auris flash` writes slot A first, and then the bootloader with an empty slot choice. After both, the
new program starts, whatever was there before. Old records of images, slots and crashes at other
places have a mark or a checksum that does not fit. Tests on the computer go every way between the
four layouts, also with an update in slot B, with crash records, and with a cable that comes off after
any sector of slot A. Then the old bootloader starts a whole program of its own layout, or none, and
the next `auris flash` repairs it.

The slots of Lite and Nano lie over Micro's places for radio calibration and factory data. So a board
with real factory data must not change from Micro to one of them. No board has any yet.

### Flash size on the chip

The image header and the bootloader both say how large the flash is. For Lite and Nano, the bootloader says
the size of the profile, also on a chip with 4 MiB. Then the ROM and the flash driver refuse
everything behind it. Micro still says 4 MiB, as before. The header says 1 MiB for Nano and both
sizes of Lite, because the format has no smaller number for the ESP32. The ROM only uses it to load the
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
of phase 4. Done when: the power-cut tests of phase 4 pass in the Lite layout. They do, on the computer,
and `storage-test` and `ota-test` pass on the ESP32.
`scripts/update_test.sh board` sends signed updates over the cable, and passes there in both sizes.

**N1. Smaller programs.** Remove the filler. Done when: `hello` takes less than 50 KiB, and starts
100 times in a row on the ESP32. This helps Micro and Lite too.

**N2. Nano runs.** As L2, in the layout with one slot. In place of an update that goes back: a write
that was interrupted never starts, and the next `auris flash` repairs the board.

**N3. Preview.** The install page and the site say that Nano and Lite work, and what they lack.

L1, L2 and N1 do not need phase 4 and can start now. L1 changes files that phase 4 also changes, so
it goes in after the flash driver.

## What L3 showed

This is about the settings and the part on the device that takes an update. The updates over the cable came
later, with [their own results](../benchmarks/updates-over-cable-esp32.txt).

**On the ESP32**, all tests pass in all four layouts without a skip, and nothing behind the profile was
written. In both sizes of Lite, 12 resets in the middle of `ota-test` did no harm. The
[results](../benchmarks/lite-updates-esp32.txt) have each test.

**On the computer**, with simulated flash and cuts of the power:

- An update, cut at every write and erase, at points 1 to 9 and 11, in the layouts of Micro and of both
  sizes of Lite. After each start, the settings, crash records, factory data and bootloader are still
  as before.
- The storage, in the settings of all four layouts, cut at every write and erase of each fifth change and
  of every rewrite of a full bank. Only in a small layout for tests is every change cut.
- The change of settings after an update, point 10, in the three layouts with two slots.

**In the emulator**, in all four layouts, without a failure:

| | Micro | Lite, 1 MiB | Lite, 512 KiB | Nano |
|---|---|---|---|---|
| `kernel-test` | 20 passed, 6 skipped | the same | the same | the same |
| `storage-test` | 18 passed | 18 passed | 18 passed | 15 passed |
| `ota-test` | 31 passed | 31 passed | 31 passed | does not build |
| `signature-test` | passed | passed | passed | passed |
| `flash-test` | 9 passed, 1 skipped | the same | the same | 4 passed, 1 skipped |
| `start-test` | 11 passed, 4 skipped | the same | the same | the same |
| `crash-test` | 3 passed, 2 skipped | the same | the same | the same |

The skipped tests cannot work there. The six of `kernel-test` are accepted. The others needed the
board, and passed there.

Three tests fail in the emulator, and only their result on the board counts. `board-test` and `bus-test` fail
on pins, buttons, the I2C bus and the ADC. `chip-test` fails on pins, but also on timers, alarms, the check that
interrupts and switches change no register, the factory address and the noise of the ADC. All three failed there
in the same way before this step. Why the checks of registers fail there is not known. On the ESP32 they passed.

In each run, nothing behind the profile was written.

**Sizes** of the programs in flash, in bytes:

| | Micro | Lite, 1 MiB | Lite, 512 KiB | Nano |
|---|---|---|---|---|
| `kernel-test` | 64,640 | 64,640 | 64,640 | 64,640 |
| `bus-test` | 64,304 | 64,304 | 64,304 | 64,304 |
| `storage-test` | 53,616 | 53,616 | 53,616 | 52,496 |
| `flash-test` | 38,928 | 38,848 | 39,120 | 30,832 |
| `signature-test` | 85,392 | 86,016 | 86,016 | 80,976 |
| `ota-test` | 114,096 | 114,096 | 114,096 | does not build |
| Largest program | 720,896 | 454,656 | 192,512 | 192,512 |

`ota-test` took 142,720 bytes before the filler was removed. In Lite with 512 KiB it leaves 76 KiB free. It also
holds the code that signs, which a product does not need.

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
