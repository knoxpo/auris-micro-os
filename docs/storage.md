# Settings and pairing keys

`crates/storage` keeps small values in flash, through restarts and power cuts. It knows no chip.
On the ESP32 it has the 64 KiB from `0x1E0000` to `0x1F0000`. No other part of Auris uses it yet.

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
| All values together | about 18 KiB | about 6 KiB |
| Sectors of 4 KiB | 12 | 4 |

Each value takes 16 bytes more than its length, which is rounded up to a multiple of 16.

- `clear` empties one kind and does not touch the sectors of the other. `clear_owner` removes
  only one owner's values.
- A pairing key that is replaced, removed or cleared is erased from flash before the call
  returns. If the power goes, `open` finishes that at the next start. Each time costs an erase of
  two sectors, so a counter that changes often does not belong there.
- A setting that is replaced or removed can stay readable in flash until the next rewrite.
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

By its tests, a rewrite comes after about 750 changes of a small setting, and each sector is
erased once in 1,500. With the 100,000 erases that flash usually allows, that is 150 million
changes.

## Damage

Each record has a checksum. If a value changed in flash, `get` returns `Damaged` and never the
wrong value. If the header of a record is damaged, its key is not known any more. Then
`was_damaged` is true, and that key has its older value or none. `was_empty` says that `open`
found nothing at all.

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
