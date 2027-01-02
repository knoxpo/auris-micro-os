# Proposal: one storage API

Status: third draft, 27 December 2026, after three independent checks. Steps 1, 2, 3 and 5 are built. The
[format](../docs/storage-format.md) is simpler than planned below: one log, without a tree, for
volumes of up to 512 blocks. Agreed: a file system of our own, the style of the program code and of
the project file, and encryption that is off unless chosen.

A program should use storage as on a normal operating system: open something by name, read, write,
and close it. It should not matter to the program whether the data is in RAM or in flash. Settings
are one user of this, not the center of it.

## Layers

| Layer | Who uses it | What it does |
|---|---|---|
| 4. Settings | Programs | Typed values with defaults |
| 3. Files | Programs | Names, open, read, write, append, rename, remove, list |
| 2. Volumes | Programs that want raw access | A named part of a disk, read and written by position |
| 1. Disk | Drivers | Read, write, erase and sync, in blocks |

Each layer only uses the one below it, and the build leaves out layers that nothing uses. A small
program can stop at layer 2.

## 1. Disk: what a driver writes

```rust
pub trait Disk {
    fn info(&mut self) -> Result<DiskInfo, DiskError>; // size, read, write and erase units
    fn read(&mut self, at: u64, buf: &mut [u8]) -> Result<(), DiskError>;
    fn write(&mut self, at: u64, data: &[u8]) -> Result<(), DiskError>;
    fn erase(&mut self, at: u64, length: u64) -> Result<(), DiskError>;
    fn sync(&mut self) -> Result<(), DiskError>;
}
```

After `sync`, everything written before it is kept, before anything that is written later. All
promises about power cuts rest on that. One error type for all disks keeps the file system in the
program once, also with several disks.

The disk says what it is, and the file system adapts:

| | RAM | The chip's flash | Outside device |
|---|---|---|---|
| Size known | When building | When building | Only when it is connected |
| Erase before writing | Yes, 512 bytes at a time, so that it behaves as flash | Yes, 4 KiB at a time | The driver says |
| Spreads the wear | Not needed | Yes | Yes, unless the device does it |
| Keeps data without power | No | Yes | Yes |
| Can disappear while in use | No | No | Yes |

So moving to another memory means writing these five functions, and nothing else. Positions have
64 bits, so that the same code and format can serve large disks on larger computers later.

## 2. Volumes: parts of a disk

A **disk** is a device, and its size is a fact. A **volume** is a part of it, and its size is what
the project asks for. Disks outside the chip are named in the board file, like all other parts.

```toml
[storage.data]
on = "flash"
size = "256 KiB"    # exactly this much, checked by the build

[storage.scratch]
on = "ram"
size = "8 KiB"      # taken from the RAM that the build report shows

[storage.photos]
on = "card"         # a disk from the board file
size = "rest"       # whatever the device has
at_least = "64 MiB" # or mounting fails with TooSmall
```

- **In the chip**, the build knows everything. It refuses volumes that overlap, that do not fit, or
  that touch the system's parts. A name that does not exist does not compile.
- **Outside**, the size is asked for when mounting. The device carries a small table of its volumes,
  so it can be read on another board. Errors are `NotThere`, `TooSmall`, `Unknown` and `Gone`.
- **No data is erased by itself.** RAM starts empty each time, and flash that is blank from start to
  end counts as new. Everything else that is not known gives `Unknown`, and only an explicit
  `format` erases it.
- **Places stay.** The build writes the place of each volume into `storage.lock`, which belongs in
  Git. In the first version, an update cannot move, shrink or grow a volume. New ones go behind it.

**One map for everything.** The bootloader, the program slots, the slot choice, settings, crash
records and volumes are in one map, made from the profile. The system's parts are in it so that
nothing can overlap them, but a program cannot open them. The bootloader and the slots stay outside
the file system, at fixed places: a device has to start also when its file system is damaged.

Raw access by position, without files:

```rust
let volume = storage::volume!("data");
volume.read(cx, 0, &mut buf)?;
volume.erase(cx, 0, 4096)?;
volume.write(cx, 0, &data)?;
```

## 3. Files: the normal way

```rust
auris::storage!(); // once, at the top of the program, like board!()

let disk = storage::mount!(cx, "data")?; // or "scratch", the rest stays the same

let mut file = disk.open(cx, "log.txt", Open::Append)?;
file.write(b"started\n")?;
file.sync()?; // from here on, it survives a power cut
file.close()?;

let mut file = disk.open(cx, "log.txt", Open::Read)?;
let n = file.read(&mut buf)?;
file.seek(0)?; // only for reading

disk.rename(cx, "new.cfg", "old.cfg")?; // whole or not at all
disk.remove(cx, "log.txt")?;
for entry in disk.list(cx)? { /* name and size */ }
let free = disk.space(cx)?;
```

Everything that it does:

| To do this | Call |
|---|---|
| Create a file, or put new content in it | `disk.put(cx, "a.txt", data)`, or `open` with `Replace` |
| Read it | `disk.get(cx, "a.txt", &mut buf)`, or `open` with `Read` |
| Add to its end | `disk.append(cx, "a.txt", data)`, or `open` with `Append` |
| Copy, also to another volume | `disk.copy(cx, "a.txt", &other, "b.txt")` |
| Move or rename, "cut and paste" | `disk.rename(cx, "a.txt", "docs/a.txt")` |
| Move to another volume | `copy`, then `remove`. After a power cut both can exist, never none |
| Delete | `disk.remove(cx, "a.txt")` |
| Make or delete a folder | `disk.create_dir(cx, "docs")`, `disk.remove(cx, "docs")` if it is empty |
| List a folder, size of a file, free room | `list`, `size`, `space` |
| Encrypt or decrypt a file | `copy` to or from an encrypted volume |

- **Safe:** after a power cut, a file has what it had at its last `sync`, never a mix.
- **Closing:** `close` does a `sync` and says if it failed. A file that is only dropped loses what
  came after the last `sync`.
- **Shared:** several threads can use one volume. Auris locks for each call, never for as long as a
  file is open. A file has one writer or several readers, otherwise `Busy`.
- **Threads first:** async tasks must not wait for flash. They get a storage thread later.
- **No heap:** open files and buffers have a fixed number and size, chosen at build time.
- **Wear:** writes are spread over the free part of the volume.
- **Folders** are in the first version.
- **Not in the first version:** changing bytes in the middle of a file. `put` replaces all of it.

## Encryption: a choice for each volume

Off by default. One line turns it on, and the program code stays the same:

```toml
[storage.private]
on = "flash"
size = "64 KiB"
encrypted = true
```

```rust
let disk = storage::mount_encrypted!(cx, "private", &key)?;
```

- Contents, names and exact sizes are hidden. Still visible: that it is an Auris volume, how much of
  it is used, and which parts change.
- A changed block, a swapped one, and a single older one are refused. An older copy of the **whole**
  volume is accepted. Mounting returns a number that only grows, so a phone can notice that.
- A wrong key gives `WrongKey`, and changes nothing. A lost key means lost data.
- The program's key only opens a random key inside the volume. So it can be changed without writing
  everything again.
- Proposed: AES-SIV, because it stays safe if a power cut makes a number repeat. The usual AES-GCM
  does not. It needs one new outside package, `aes-siv`, which **needs a yes** before step 4.
- The program's key is 32 random bytes, never a PIN or a password.
- Settings, pairing keys and crash records are not encrypted by this.

**The key decides what it is worth:**

| Key from | Stops | Does not stop |
|---|---|---|
| A constant in the program | Practically nothing | Anyone with an update file |
| Random, in the chip's flash | Someone with only the outside card | Anyone with the device and a cable |
| Random, from the phone at each start | Someone with the device without power | Someone who recorded the unlocking, changed the firmware, or has the device while it runs |

Keys in permanent fuses are not in the first version.

## The format on the disk

It has to be right from the first version, because devices keep it for years:

- **One log decides.** Every change, also a rename, becomes valid through one checked record in one
  log. Behind the log is a sorted tree of the files, so mounting never reads the whole disk.
- **Small checked units**, of 256 or 512 bytes, so that adding to a file needs no erase each time.
  Step 1 chooses the size by measuring.
- **Small files** and the end of each file live inside the record itself, without a block.
- **Damage is not a power cut.** If the newest state was complete once and is broken now, the answer
  is `Damaged`, and never silently an older state.
- **Cells that were cut** can read differently each time. So nothing is added to a block that an
  earlier start was filling, and the simulator behaves like that too.
- **Room is kept back**, so that a full volume can still delete. When little is free, these blocks are
  tested first, so that this also holds with up to 16 bad blocks.
- A version, and three kinds of marks for later abilities: ignore, only read, refuse.
- A tool for the computer reads the same format, with the same code.

The first version is meant for up to about 10,000 files. Large disks need a stored map of the free
places, which the format has room for.

## 4. Settings: on top

Typed values with defaults, as `settings.volume.set(7)`. The store on `feature/storage` already
does the hard part, and stays the place for settings and pairing keys. It keeps its own area, so a
full data volume can never stop a device from pairing.

## Data in RAM

A RAM volume has the same API and is empty after each start. For single values and buffers, a
program needs no storage at all: plain Rust variables, and the kernel's `Mutex` and `Queue` between
threads. A pool of equal blocks for data that comes and goes is a possible later step. Auris stays
without a general heap, because a heap can run out while a device works.

## Size and room

| | Code on the ESP32 | |
|---|---|---|
| Settings store | about 9.3 KiB, with `migrate` | Measured in `storage-test` |
| Disk and volumes, as built in step 2 | 2.8 KiB, for a volume in RAM and one in flash. 0.4 KiB of it is in instruction RAM | Measured with `scripts/fs_size.sh`, with the flash driver |
| Files with everything in the table of calls, as built in step 1 | 12.8 KiB, or 5.5 KiB only to read | Measured with `scripts/fs_size.sh` |
| Both together | 15.6 KiB of the 16 KiB | Measured with `scripts/fs_size.sh` |
| Stack of the deepest call | 3.1 KiB, of which 0.9 KiB are the disk and the driver | Calculated by `scripts/fs_size.sh`, without the ROM |
| Lock of the kernel, if nothing else uses it | about 2.7 KiB | Measured in `bench` |
| Encryption | 2 to 3 KiB with Bluetooth in the program, else 7 to 8.5 KiB | Partly measured |

**Small is a rule, not a wish.** Disk, volumes and files with everything in the table above have a
goal of 8 KiB, and a hard limit of 16 KiB. Step 1 showed that the goal is too low for all of these
calls: leaving out single promises saves little, and most of the code is the log itself. Each
group of calls costs nothing if a program does not use it. The size of each is measured on every
change, and if the limit does not hold, features go before anything else is built.

The limit includes the flash driver and what is in instruction RAM. Left out is only what every program
with the `auris` package has anyway, such as reading flash for the crash record. After step 2, 424 bytes
are left. So each later step has to make something smaller first, or needs a new decision about the
limit.

| Profile | Room for a volume in flash |
|---|---|
| Nano, and Lite with 512 KiB | None. RAM volumes and settings only |
| Lite with 1 MiB | None in its first layout. Later a second fixed layout with 128 KiB, for smaller slots |
| Micro | None inside its 2 MiB. The first board has 2 MiB more behind it |

A small volume loses a good part to order: of 64 KiB, about 39 KiB are left for files. The build
report shows it. The smallest volume has 8 blocks: 4 KiB in RAM, and 32 KiB in flash.

## Steps

1. **Format and simulator.** First the longest erase is measured on the ESP32, with `flash-test`,
   because it stops everything else in the chip. Then the format in writing, a disk on the computer
   that can cut the power at any write, wear out and disappear, the tool that reads the format, and
   a trial. Done when: the trial stays within 16 KiB, and survives a cut at every write.
2. **Disk and volumes** for RAM and flash, with the map. Done when: one program runs unchanged on
   both on the ESP32, and nothing outside its volume is ever written.
   Built, as `RamDisk`, `FlashDisk` and `Volume` in `crates/fs`, and `volumes` in
   `auris-kernel-esp32`. `volume-test` passed on the ESP32 on 28 December 2026, with
   [these results](../benchmarks/volume-test-esp32.txt). The program still names the place and size of
   its volume itself. That the build does this, and refuses volumes that overlap, comes with step 5.
   Until then, only `volumes` keeps to the region for volumes. A program that calls `FlashDisk::new`
   itself can give it any region, also one of the system, and nothing refuses that.
3. **Files.** Done when: the power is cut at every write and erase, and each file is whole
   afterwards.
4. **Encryption.** Done when: no content or name can be found on the disk, changed, swapped and older
   blocks and wrong keys are refused, and a restored copy gives nothing away.
5. **In the `auris` package:** the macros, typed settings, an example and documentation.
   Built, and described in [files](../apps/docs/content/docs/sdk/storage.md). The example `examples/esp32/files`
   passed in the emulator, and not yet on the ESP32. Two things differ from the plan: `list` takes the folder, and
   the settings are [`auris::settings!`](../apps/docs/content/docs/sdk/settings.md), which was built first.
6. **Outside devices.** They need an SPI driver first, and a real device to test with.

## Decided on 27 December 2026

- Files and volumes, with our own file system.
- The style of the program code and of `[storage.<name>]`.
- Encryption is possible for each volume, and off by default.
- Files, folders, copy, move and delete in the first version, in as little code as possible.
- The volumes of Micro lie behind the first 2 MiB, on boards that have more flash.

## Still open

1. **Which key comes first?** Proposed: the program hands over the key, so every source in the table
   is possible, and Auris does not pretend that a key in flash is safe.
2. **Outside devices last?** Proposed: yes, but the format and `Disk` are tested for them from step 1.
3. **The package `aes-siv`**, before step 4.
