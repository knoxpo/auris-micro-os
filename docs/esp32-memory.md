# Memory of the ESP32

Section 5.3 of the PRD, compared with what `bare-start` found on the ESP32 (revision 3.1) on
26 December 2026. The map is in [auris-memory.x](../ports/esp32/runtime/auris-memory.x).

| Region | PRD | Addresses | Size | Tested | Result |
|---|---|---|---|---|---|
| Main data RAM | 128 KiB | `3FFC0000` to `3FFE0000` | 131,072 bytes | 124,684 bytes | Good, same size |
| Upper data RAM | 96 KiB | `3FFE7E30` to `40000000` | 98,768 bytes | all | Good, 464 bytes more |
| Instruction RAM | 127 KiB | `40080400` to `400A0000` | 130,048 bytes | 128,220 bytes | Good, same size |
| Bluetooth controller | 64 KiB | `3FFB0000` to `3FFC0000` | 65,536 bytes | all | Good, same size |

The test writes a different value to every word of all regions, reads everything back, and
then does the same with every bit reversed. No word was wrong, so no two of these addresses are
the same memory either. It is one pass at 240 MHz, after an earlier one at 40 MHz, not a long run.

The untested bytes were in use: the program's own code, statics and stack. The numbers change a
little with each build.

## Differences

- **Upper data RAM** has 464 bytes more than 96 KiB.
- **Instruction RAM** has 1 KiB more in front of it, from `40080000`, for the vectors. The PRD
  leaves it out. It was not tested, but exceptions and register windows work from there.
- **The Bluetooth region** is ordinary memory until the controller uses it. A program without
  Bluetooth could have these 64 KiB. Our map leaves them free for now.
- **32 KiB that the PRD does not list:** `40078000` to `40080000`, tested and good. It becomes
  the cache of the second core, and our bootloader runs there. It is free only while the second
  core is off. A program with [the second core](../apps/docs/content/docs/kernel/second-core.md) gives it to that cache.

## With the radio

`ports/esp32/radio` uses the 64 KiB of the controller, and 48 KiB of the upper data RAM as a heap
of its own. The linker script keeps everything else out of both. The closed libraries also take 36 KiB of
instruction RAM. [Sizes](../benchmarks/radio-start-374ca4e9c3f8.txt) of a first program with it.
On the board, that program used at most 11,344 bytes of the heap and 1,632 of the 5,120 bytes of the
library's stack, while advertising and listening, [without a connection](../benchmarks/radio-start-cee4c15a6961.txt).

The [`bluetooth` example](../benchmarks/bluetooth-fa7c9ffdc383.txt) also has the host. Its static data takes 50,892 bytes
of the main data RAM, among them 29,696 for all stacks and 11,508 for the host. These numbers are
from the build. Written with the `auris` package, the example takes 848 bytes less, and [each further
connection](../benchmarks/bluetooth-api-564c289a34a7.txt) between 832 and 896 more.

During [an hour with an iPhone](../benchmarks/bluetooth-hour-iphone-227fd1c.txt), which had paired, that example
used at most 11,328 bytes of the heap, 12,352 of the 16,384 bytes of the stack with the host, and
1,632 of the 5,120 bytes of the library's stack. The stack with the host has
[20,480 bytes](../benchmarks/bluetooth-stack-f0bba32.txt) now.

The controller also has first values at `3FFAE6E0` to `3FFAFF10`, in the gap below its region.

## In the PRD's gaps, not tested

- `3FFAE000` to `3FFB0000` and `3FFE0000` to `3FFE7E30` hold the ROM's data and its stacks for
  both cores. We use 11 KiB of it, the old stack of core 0, to report exceptions. A program with the second
  core uses the memory below `3FFE7DC0`, the old stack of core 1, for exceptions there. That was only tried in the emulator.
- `40070000` to `40078000` is the cache of core 0.
- 16 KiB of RTC memory. The PRD does not mention it. The map has the slow half, 8 KiB from
  `50000000`. Crash records use the first 716 bytes: a record that is not in flash yet, and the
  names of all threads.
