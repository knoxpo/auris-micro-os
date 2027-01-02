# Settings and pairing keys

`crates/storage` keeps small values in flash, through restarts and power cuts. It knows no chip.
Only the security epoch of `crates/ota` uses it so far, in each program with `auris::update`. Its place on the ESP32 depends on the profile:

| | Micro | Lite, 1 MiB | Lite, 512 KiB | Nano |
|---|---|---|---|---|
| Place | `0x1E0000` | `0x0F0000` | `0x070000` | `0x00A000` |
| Sectors of 4 KiB for settings | 12 | 6 | 6 | 2 |
| All settings together | about 18 KiB | about 9 KiB | about 9 KiB | about 3 KiB |
| Sectors for pairing keys | 4 | 2 | 2 | none |
| All pairing keys together | about 6 KiB | about 3 KiB | about 3 KiB | none |

`Layout::new(SETTINGS, SECTOR)` makes this split, and stops the build for a region of another size.
In Nano, each call for a pairing key returns `NoPairing` and does not touch flash. It has no radio
either. `storage-test` passes on the ESP32 in all four profiles.

## Keys

A key is a constant with a kind, an owner, a number and a limit:

```rust
const APP: Owner = Owner::new(1, 1); // number and version
const VOLUME: Key = Key::setting(APP, 1, 4); // number, and at most 4 bytes
const BOND: Key = Key::pairing(APP, 1, 64);
```

| Limit | Settings | Pairing keys |
|---|---|---|
| One value | 256 bytes | 256 bytes |
| Keys, with one for each owner's version | 64 | 64 |

Each value takes 16 bytes more than its length, which is rounded up to a multiple of 16.

- Owner numbers from `0xFF00` belong to the system. Of each kind, their values have 496 bytes and six
  keys of their own, so a program that fills the store does not lock them out. `0xFF01` is the lowest security epoch that
  updates may have, with the start of the SHA-256 of the product name. `clear` removes that too, and the next start of a program that uses it stores
  its own again. `0xFF02` belongs to `crates/pairing`: the count of wrong label codes, the name, and
  the known phones. `0xFF00` is the mark of a loss, see [Damage](#damage).
- The first version of the store had 64 bytes and two keys for the system. The format is the same, so each
  version reads what the other wrote. But if a program with the first version returns to a device
  with values of `crates/pairing`, it cannot raise its epoch, and gets `Full`.
- `clear` empties one kind and does not touch the sectors of the other. `clear_owner` removes
  only one owner's values.
- A pairing key that is replaced, removed or cleared is erased from flash before the call
  returns. If the power goes, `open` finishes that at the next start. Each time costs an erase of
  two sectors, so a counter that changes often does not belong there.
- A setting that is replaced or removed can stay readable in flash until the next rewrite.
  Until then, damage can also bring it back. `erase` removes one value of either kind and leaves
  nothing of it, for an erase of flash each time.
- Nothing is encrypted. Whoever can read the flash can read the keys.

## Power cuts

The sectors of a kind are two halves, the banks. One has the values, the other is empty. New
values are added behind the old ones. When the bank is full, the values that still count are
copied to the other bank, then one write makes that bank the valid one, and then the full one is
erased. So both wear the same.

- A record is written in three steps, each read back: its header, its value, and a mark that it
  is complete. Without the mark it does not count, and the old value stays.
- Clearing, a migration and replacing a pairing key are such copies too. They count as a whole,
  with one write.
- An erase ends with a mark too. Without it, the bank is erased again.
- If flash reports an error, the call cannot say whether its change counts after a restart. The
  next change first rewrites the bank with what the store had before the error. So once a call
  succeeds, its result stays.

A program can fill three quarters of a bank. The rest keeps room for changes, so that a nearly
full store does not erase flash for each of them. Beyond that, `set` returns `Full` and changes
nothing.

In Micro, by its tests, a rewrite comes after about 750 changes of a small setting, and each sector is
erased once in 1,500. With the 100,000 erases that flash usually allows, that is 150 million
changes. The banks of Lite are half as large and those of Nano a sixth, so there it is about 75 and
25 million.

## Damage

Each record has a checksum. If a value changed in flash, `get` returns `Damaged` and never the
wrong value. If the header of a record is damaged, its key is not known any more. Then
`was_damaged` is true, and that key has its older value or none. `was_empty` says that `open`
found nothing at all.

`has_lost` is true if damage took a value or brought back an older one. A record without a value keeps that
through rewrites and restarts, until `clear`. It is also true if the area held something but no valid
bank, for example what another firmware left there. An area that was only erased has lost nothing,
also if the power went while it was prepared.

Not covered: a sector that is worn out is an error, and not replaced by another one. One cell that
does not erase is enough: changes fail, and after a restart `open` fails too, also if the values
themselves could still be read. A write that
was cut can leave cells that read differently each time, and the tests do not simulate that.

## Settings and updates

Each owner has a version for the way it keeps its values. The store refuses a key with another
version, with `OtherVersion`. That gives an update these steps:

1. The new firmware starts on trial. With keys of the old version, it reads and writes what the
   old firmware understands.
2. If it does not confirm, the old firmware returns and finds its settings.
3. Once `auris_boot::confirm` has worked, the new firmware calls `migrate`. That reads the old
   values and stores the new ones. After a power cut, either all are old or all are new. If they are old,
   the next start does it again.

The store does not check that the firmware is confirmed. The caller has to.

If the old firmware returns after the migration, for example because the new image was damaged,
it gets `OtherVersion` instead of wrong values. It can start from nothing with `clear_owner`.
