---
description: How a program takes signed updates over the USB cable, and the messages on the line.
branch: main
code:
  - crates/link/src/frame.rs
  - crates/link/src/reader.rs
  - crates/ota-link/src/message.rs
  - crates/ota-link/src/service.rs
  - ports/esp32/start/src/update.rs
  - examples/esp32/update-test/src/main.rs
  - scripts/update_test.sh
  - scripts/update_line.py
  - examples/esp32/update-power/src/main.rs
  - crates/ota-link/tests/power.rs
  - benchmarks/updates-over-cable-esp32.txt
  - benchmarks/phase-4-together-esp32.txt
---

# Updates over the cable

A program can take a signed update over the serial line, while it runs and prints. [`auris ota install`](../cli/ota.md#auris-ota-install) sends it.

It passed on the ESP32 with the profiles `micro` and `lite`. [What was tested](#what-is-tested) says what ran where. In `micro`, it also survived [6 real power cuts](../../../../../benchmarks/power-cuts-and-clock-esp32.txt), and [7 more](../../../../../benchmarks/power-pulls-at-points-esp32.txt), each at a point of its own.

## Add it to a program

Make a key with [`auris ota key`](../cli/ota.md#auris-ota-key), and turn on the feature `update` of `auris` in `Cargo.toml`. Then give updates a thread:

```rust
use auris::update::{self, Epoch, Product};

const PRODUCT: Product = Product {
    name: env!("CARGO_PKG_NAME"),
    board_revision: 1,
    epoch: Epoch::new(0),
    keys: &[(1, *include_bytes!("../lamp.pub"))],
};

#[auris::thread(priority = 3, stack = update::STACK)]
fn updates(cx: ThreadCx) -> ! {
    update::over_cable(cx, &PRODUCT, || Ok(()))
}
```

Add `updates` to the `threads` of `#[auris::main]`. Write this first version with `auris flash`. All later ones can come as updates.

`epoch` is the [security epoch](updates.md#the-security-epoch). Raise it in a release that fixes a security problem. `auris ota sign` reads it from the program. Once this version is confirmed, the device keeps the number in its settings and refuses each release of this product with a lower one, also if somebody writes an old program over the cable later. If the settings cannot be read or written, the device prints that and compares with the number of its program.

- `over_cable` never returns, and has the settings to itself, or shares them with [`auris::settings!`](../sdk/settings.md). That is the way to have settings beside updates, and such a program must not use `auris-storage` at all. Without it, a program that uses [`auris-storage`](../../../../../docs/storage.md) directly may do that only before this thread starts, or in it before the call, and must not use that store afterwards. Nothing checks this. A store that was opened before does not know what the update thread wrote, and its next changes can remove the epoch.

The last argument decides whether the device may update now. Return `Err(NotReady::Busy)`, `Power` or `OutputActive`, and the device refuses. It is asked at the offer, before each part of 1 KiB is written, before the last check, and before the restart. So it has to answer at once. For the power, [`board::enough_power()`](../sdk/power.md#before-an-update) does.

A no in the middle keeps what has arrived. `auris ota install` asks again for 30 seconds, then stops, and the same command goes on later. The restart waits for as long as the answer is no. An output that turns on right after a yes can still meet one erase, in which no thread runs for up to 23.8 ms.

- The thread takes **all serial input**. The program cannot read any itself. If another thread has the cable already, this one prints that and ends. For a [shell](../sdk/shell.md) beside updates, one thread does both.
- A thread that is more urgent must not work for longer than 80 ms without a pause. Otherwise input gets lost, and the transfer takes longer.
- A less urgent thread that prints without a pause does not stop the replies. On the ESP32, the transfer took 6 to 8% longer beside such a program.
- With `nano`, the build stops, because Nano has one slot.

In a new project, all of this takes 78 KiB of flash, 17 KiB of data memory, 16 KiB of it for the stack, and 26 KiB of instruction memory. The thread used up to 8,784 bytes of the stack on the ESP32. A program without the feature stays the same to the byte.

### If the epoch is too high

`auris flash` keeps the settings, and with them the number. If a device has confirmed one that was too high by mistake, give your next releases at least the same number. On a board beside you, you can erase it instead. **This erases all settings.** In `micro`, for example:

```bash
espflash erase-region 0x1E0000 0x10000
```

| Profile | Start | Length |
|---|---|---|
| `micro` | `0x1E0000` | `0x10000` |
| `lite`, 1 MiB | `0x0F0000` | `0x8000` |
| `lite`, 512 KiB | `0x070000` | `0x8000` |

The number belongs to the name of the product, so that of another project on the same board does not matter.

## What the device does

```steps From the offer to the new version
# Offer | The manifest and its signature
- [Checks](updates.md): Signature, product, board, size and version. Flash is not erased before all of them pass
# * Parts | At most 1 KiB each, in order
- Progress: Saved every 64 KiB
# Finish | The device reads the whole image back and compares its SHA-256
# Restart | 1.5 seconds later, if the program agrees
- [Trial](trial.md): The new version has to run for five seconds, or pass its self-test within 60 seconds if it has a supervisor. Otherwise the old one comes back
```

The transfer needs no trust in the cable. Whatever arrives, only an image that a known key has signed is ever selected.

Somebody at the cable without a key can still be a nuisance:

- **Take time.** A signature check takes 0.16 s on the ESP32. The device rests for one second before it answers an offer that needed one, so a flood of offers leaves most of the time to the other threads. On the ESP32, a less urgent thread kept 86% of its time or more during 15 seconds of such offers without a pause, and 96% during hellos. An update right after that worked.
- **Undo a transfer.** Parts of another release that is signed and newer replace what has arrived so far. Your releases are such files, if people can download them. Nothing wrong gets installed, but the transfer starts again.
- **Wear out flash.** The same parts erase sectors, again and again. Offers alone erase nothing after the first ones.

## The messages

The computer asks, and the device answers. If no reply comes, the computer sends the same request again. Each request says what it is about, so the device can get it twice, late or not at all. A part that is not the next one is not written, and the reply names the one that is.

| Kind | Request | Holds |
|---|---|---|
| 1 | Hello | Nothing |
| 2 | Offer | The signature, 64 bytes. Then the manifest, up to 256 bytes |
| 3 | Part | Release, 4 bytes. Offset, 4 bytes. Then 1 to 4096 bytes of the image |
| 4 | Finish | Release, 4 bytes |

| Kind | Reply | Holds |
|---|---|---|
| 129 | Status | The running version, 3 times 2 bytes. Its state, 1 byte. Then the product, up to 32 visible ASCII characters |
| 130 | Ready | Release, 4 bytes. Offset of the next part, 4 bytes. The largest part that the device takes, 2 bytes |
| 131 | Done | Release, 4 bytes. The new version starts at the next restart |
| 132 | Refused | The reason, 1 byte |

Numbers have the lowest byte first. *Release* is the CRC-32 of the manifest. It protects nothing, and only keeps late parts of one release out of another. The state is 0 for a confirmed version, 1 for one on trial, and 2 when the restart is about to come.

| Reason | Meaning | Reason | Meaning |
|---|---|---|---|
| 1 | No second slot | 11 | Needs a newer bootloader |
| 2 | Manifest not readable | 12 | Another flash layout |
| 3 | Unknown key or wrong signature | 13 | The program is busy |
| 4 | Another product | 14 | Too little power |
| 5 | Another board revision | 15 | An output is on |
| 6 | Another profile, flash size or chip | 16 | The running version is on trial |
| 7 | Too large | 17 | Flash failed |
| 8 | The same version | 18 | Wrong length of a part |
| 9 | An older version | 19 | The image is not the signed one |
| 10 | An older security epoch | 20 | No such offer, for example after a restart |

After a restart of the device, a part gets reason 20. The computer then offers the release again, and the reply says where to go on.

The reply to Finish can get lost right before the restart. Then the computer offers the release again too. Reason 8 or 16 now means that the new version runs. After reasons 13 to 15 in the middle of a transfer, the computer sends the same request again a little later.

## The frames

The messages share the line with the text of the program. Each one is in a frame:

| Bytes | Holds |
|---|---|
| 0 | The version of this format, 1 |
| 1 | The kind of message |
| 2 to 3 | A number that the computer chooses. The reply repeats it |
| from 4 | The message |
| last 4 | CRC-32 of all bytes before |

These bytes are encoded with COBS, which leaves no zero byte in them, and stand between two zero bytes. Text holds no zero bytes, so it is never part of a frame. Whatever is between two zero bytes counts only with the right version, length and checksum. Everything else is ignored.

The receiver has one buffer of fixed size, and what does not fit is dropped up to the next zero byte. It allocates nothing, and never waits for the rest of a frame.

The messages know nothing about the frames. A transport that keeps messages apart by itself, such as Bluetooth, can carry the same ones without them.

## Why no byte is lost

While flash is erased, no thread runs. Received bytes then have to wait.

| | |
|---|---|
| One byte at 115200 baud | 0.087 ms |
| The longest erase that we measured on the ESP32 | 23.8 ms, or 275 bytes |
| Room in the driver | 1024 bytes, or 89 ms, and 64 more in the chip |

The interrupt for input is in RAM and goes on during an erase. So even a computer that sends without a pause stays within the room, as long as the thread reads again within 89 ms. `chip-test` showed the driver's part on the ESP32: 65,536 bytes at full speed during 40 erases, and none was lost.

The protocol does not need that much. The computer waits for the reply to each part, and the device replies after it has written it. So nothing arrives during an erase, except a request that is sent twice. If a byte is lost all the same, the checksum is wrong, and the part is sent again.

## How long it takes

[Measured](../../../../../benchmarks/phase-4-together-esp32.txt) on the ESP32 in `micro`, with an image of 120 KiB:

| | |
|---|---|
| Offer, with the signature check and one second of rest | 1.3 s |
| Transfer of each KiB, on average | 110 to 111 ms |
| One part of 1 KiB, from request to reply | 98 to 150 ms, typically 101 |
| Finish, which checks the image and selects its slot | 0.19 to 0.21 s |
| All of `auris ota install`, with the restart and the trial | 22 s |

91 ms of each part is the line itself. No request had to be sent twice.

## What is tested

On the computer, the real `auris` command sends releases over a pseudo terminal to the real service, with simulated flash in the layout of `micro`:

- Frames are lost, damaged, doubled and cut, with text between them.
- The transfer breaks at every part and goes on.
- The device restarts in the middle, and the serial line closes.
- The reply to the finish is lost, and an old reply comes late.
- The program says no in the middle, or never agrees to the restart.
- The power service says no, because the made-up voltage falls or there is no battery.
- These are refused: a wrong key, another product, an older version, a damaged file, and an image that is too large.

The tests of the messages, the frames and the service also run in the layouts of both sizes of `lite`.

On the ESP32, `scripts/update_test.sh board` passed in `micro` and in both sizes of `lite`: refusals, Ctrl-C and going on, a program that says no, a trial that works, one that crashes, and one whose self-test never passes. The last two go back. A release with a lower epoch is refused, also by an old program that was written over the cable. These are [the results](../../../../../benchmarks/phase-4-together-esp32.txt). In all three, updates also came through beside a program that prints without a pause, and after floods of wrongly signed offers and of hellos.

In `micro`, the board was reset 35 times at random moments of updates: during the transfer, the finish, the selection, the wait for the restart, and the trial. Each time a whole version started, the old one or the new one. Then `auris ota install` went on by itself, or worked when it ran again. The reset line stops the chip and not its power, so this is not a power cut.

In the emulator, `scripts/update_test.sh emulator` runs the whole way with a real program. It [passes](../contributing/scripts.md#updates-over-the-cable) in `micro` and in both sizes of `lite`. The test program says no at the first offer, during the transfer, and for ten seconds before the restart. The emulator says nothing about the speed of the line, or about flash that blocks for a while.

Two more tests [passed on the ESP32](../../../../../benchmarks/log-and-update-points-esp32.txt) in `micro`. One [stops the device at each of the 11 points](../contributing/scripts.md#a-stop-at-each-of-the-11-points) where the power may go. In the other, the program [asks the power service](../contributing/scripts.md#updates-and-the-power-service). A reset ended the device there and the voltage was made up, so neither says anything about real power. Then a person pulled the cable [at 7 of these points](../../../../../benchmarks/power-pulls-at-points-esp32.txt), once at each, and all passed.

Not tested yet: a real power cut in `lite`, or in the middle of each write of a normal program, more than one board, and Windows or Linux as the computer.
