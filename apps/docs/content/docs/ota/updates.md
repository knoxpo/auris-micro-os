---
description: How a program checks a signed update, writes it to the other slot, and goes on after a break.
branch: phase/4-ota-core
code:
  - crates/ota/src/lib.rs
  - crates/ota/src/keys.rs
  - crates/ota/src/manifest.rs
  - crates/ota/src/progress.rs
  - crates/ota/src/epoch.rs
  - crates/boot/src/region.rs
  - examples/esp32/ota-test/src/main.rs
---

# Take an update

The package `auris-ota` takes an update in parts and writes it to the slot that does not run. It does not care how the parts arrive. [Updates over the cable](cable.md) are the one way that exists, and a program that uses them needs nothing from this page.

A test, `ota-test`, updates itself with a copy of its own image. It passes on the ESP32 with the profile `micro`.

```steps From a signed manifest to a new version
# The program calls begin | With the manifest and its signature. Nothing is written before every check has passed
- Signature: ECDSA P-256, by a key that the device knows
- Fit: Product, board revision, target, size, bootloader and flash layout
- Version: Newer than the running one
# * It calls write for each part | In order, at most one sector of 4 KiB at a time
- Progress: Saved every 64 KiB
# It calls finish | Reads the whole image back, compares its SHA-256, and selects the slot
# The device restarts
- [The trial](trial.md): The new version has to confirm that it works
```

## Which profiles take updates

`micro` and both sizes of `lite` have a second slot. The places for the slots and the progress come from the layout that the program is built for:

```rust
use auris_chip_esp32::{FLASH, LAYOUT};

let device = Device { layout: LAYOUT, progress: FLASH.update_progress, running, /* ... */ };
```

[Nano](../boards/profiles.md#nano) has one slot, so `update_progress` is `None`. There `begin` answers `Refusal::NoUpdates` before it reads or writes anything, and the limited flash lets nothing be written.

## Keys

The device holds only public keys, in a list in the program. Each has an ID, and the manifest names the one that signed it.

```rust
use auris_ota::{Keys, PUBLIC_KEY_LEN};

const KEYS: &[(u32, [u8; PUBLIC_KEY_LEN])] = &[(1, RELEASE_KEY)];
let verifier = Keys(KEYS);
```

An unknown ID, a key that is not a point on the curve and a wrong signature are all refused in the same way. With an empty list, every update is refused.

The mathematics comes from the packages `p256` and `ecdsa` of RustCrypto. Only a program that uses `auris-ota` or `auris-signature` gets the signature check. `hello` holds none of it. Pairing over Bluetooth also uses `p256`. [`auris ota`](../cli/ota.md) makes keys and signs releases.

## When the device is busy

The last argument of `begin` lets the program refuse. It is asked after the signature and all other checks, and before anything is written:

```rust
let mut update = device.begin(&mut flash, manifest, &signature, |_| {
    if output_is_on() { Err(NotReady::OutputActive) } else { Ok(()) }
})?;
```

The reasons are `Busy`, `Power` and `OutputActive`.

## The security epoch

A release that fixes a security problem gets a higher epoch in its manifest than all before it. The device keeps the lowest epoch that it accepts in its [settings](../../../../../docs/storage.md), and refuses an update with a lower one.

[`auris::update`](cable.md) does all of this by itself with the epoch of its `Product`. A program that uses `auris-ota` directly does it like this:

```rust
let lowest = auris_ota::epoch::raise(&mut storage, &mut flash, &LAYOUT, running, "lamp", OWN_EPOCH)?;
let device = Device { product: "lamp", epoch: lowest.epoch, /* ... */ };
```

Call it at each start. It raises the number only if the running version is confirmed, so while a version is on trial, the one before it stays welcome. Tests on the computer cut the power at every write and erase, together with the confirmation. In these tests, the number never goes down, and never goes up before the confirmation. If the power goes between the two, the next start makes up for it.

The number belongs to the product. A program with another product name starts from its own, and replaces the number once it stores one above 0.

Damage to the settings can lose the number. Then `lowest.lost` is true, and `auris::update` prints that the settings were empty or damaged. So it does at the first start of a new device. The number of the running program always counts, and a confirmed one is stored again.

The store keeps 64 bytes for this number that no other value can take, so it has room also when the program has filled the store. An error means that flash does not work, or that another version of Auris wrote the settings. What then is up to the program. `auris::update` prints the error and goes on with its own epoch, so that a repaired version can still come over the cable.

**This stops accidents, and nobody who has the board in hand.** The number lies in ordinary flash, and with a cable everybody can erase it or write any old program. Clearing all settings removes it too, until the next start.

`trial-test` passed on the ESP32 on 28 December 2026, in Micro and both sizes of Lite, with [these results](../../../../../benchmarks/device-health-and-recovery-esp32.txt). Clearing the settings by hand has not been tried there.

## Limited flash

`Device::limit` gives a view of flash for the update:

| Part of flash | Read | Write and erase |
|---|---|---|
| The slot that does not run | Yes | Yes |
| The two sectors of the slot choice | Yes | Yes |
| The progress of the update | Yes | Yes |
| The running slot | Yes | **Never** |
| Everything else | No | No |

It reads back what it writes. Use it for all calls, also to confirm the new version after the restart:

```rust
let mut flash = device.limit(&mut windowed, || cx.sleep(Duration::from_millis(20)));
let mut update = device.begin(&mut flash, manifest, &signature, |_| Ok(()))?;
update.write(&mut flash, update.written(), part)?;
```

The last argument of `limit` runs after each sector, and each time that a read gets past a multiple of 16 KiB, as in [flash windows](../kernel/flash-windows.md#write-from-a-thread).

## Stack

Give the thread that takes the update a stack of 16 KiB, as `ota-test` does. In the emulator, the thread of `ota-test` used up to 8,176 bytes while another thread did the signing, which a product does not need. On the ESP32 it used up to 8,668 bytes with the signing in it. So 8 KiB is not enough to be safe.

## After a break

Call `begin` again with the same manifest, and go on at `written()`. What is already in the slot is read back and compared first. Another manifest starts from zero, and so does a slot that no longer holds what was written.

## What is tested

Tests on the computer cut the power at every write and erase of an update, on simulated flash, with the layouts of `micro` and of both sizes of `lite`. They use the limited view. One of them does it with the real signature check.

`ota-test` restarts the chip in the middle of an update, lets one version confirm itself and another one not. It also shows that these are refused: a changed manifest, a wrong key, an unknown key ID, an older version, a changed byte in the image, and a write to the running slot. It passes on the ESP32 in `micro` and in both sizes of `lite`. In `micro`, writing an image of 142,720 bytes took up to 1.5 seconds, and one part of 1024 bytes up to 33.5 ms. The board was also reset at 14 random moments and always started the confirmed version. Real power cuts were tried with [updates over the cable](cable.md).
