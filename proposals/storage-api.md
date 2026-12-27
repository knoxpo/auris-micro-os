# Proposal: one storage API

Status: second draft, 27 December 2026. Nothing here is built. Agreed: a file system of our own, the
style of the program code and of the project file, and encryption that is off unless chosen.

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
    type Error;
    fn info(&mut self) -> Result<DiskInfo, Self::Error>; // size, units, needs erase, keeps data
    fn read(&mut self, at: u64, buf: &mut [u8]) -> Result<(), Self::Error>;
    fn write(&mut self, at: u64, data: &[u8]) -> Result<(), Self::Error>;
    fn erase(&mut self, at: u64, length: u64) -> Result<(), Self::Error>;
    fn sync(&mut self) -> Result<(), Self::Error>;
}
```

The disk says what it is, and the file system adapts:

| | RAM | The chip's flash | Outside device |
|---|---|---|---|
| Size known | When building | When building | Only when it is connected |
| Erase before writing | No | Yes, 4 KiB at a time | The driver says |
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
- **Nothing is formatted by itself.** A device with unknown content gives `Unknown`, and only an
  explicit `format` erases it.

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
let disk = storage::mount!("data")?; // or "scratch", the rest stays the same

let mut file = disk.open(cx, "log.txt", Open::Append)?;
file.write(b"started\n")?;
file.sync()?; // from here on, it survives a power cut
file.close()?;

let mut file = disk.open(cx, "log.txt", Open::Read)?;
let n = file.read(&mut buf)?;
file.seek(0)?;

disk.rename(cx, "new.cfg", "old.cfg")?; // whole or not at all
disk.remove(cx, "log.txt")?;
for entry in disk.list(cx)? { /* name and size */ }
let free = disk.space(cx)?;
```

- **Safe:** after a power cut, a file has what it had at its last `sync`, never a mix.
- **Shared:** several threads can use one volume. Auris does the locking.
- **No heap:** open files and buffers have a fixed number and size, chosen at build time.
- **Wear:** writes are spread over the volume.
- **First version:** names in one level. The format has room for folders.

## Encryption: a choice for each volume

Off by default. One line turns it on, and the program code stays the same:

```toml
[storage.private]
on = "flash"
size = "64 KiB"
encrypted = true
```

```rust
let disk = storage::mount_encrypted!("private", &key)?;
```

- Contents, names and sizes of files are encrypted. A changed or foreign block is noticed, not only
  unreadable. That a block was put back to an older state is harder to notice, and is open.
- A wrong key gives `WrongKey`, and changes nothing.
- It costs room in each block, time, and code. Volumes without it carry none of that code.
- We write the file system ourselves, but not the ciphers. Those come from a reviewed library, or
  from the AES unit of the chip.

**The key decides what it is worth.** If the key lies in the same flash, whoever reads the flash has
both. Three sources, from weak to strong:

| Key from | Protects against |
|---|---|
| The chip's own flash | Someone who takes only the outside card or chip |
| The user or the phone, at each start | Someone who has the whole device, while it is off |
| Permanent fuses of the chip | The same, without a user. It cannot be undone, so only on a spare board, later |

## The format on the disk

It has to be right from the first version, because devices keep it for years:

- A version, the block size, and a mark for each optional ability. An older Auris refuses a volume
  with an ability that it does not know, instead of damaging it.
- A checksum for each block, or the proof of the cipher in its place.
- New data goes to a free place, and one small write makes it valid. That is what survives power
  cuts, and it spreads the wear.
- Room for folders, times and large files, also where the first version does not use them.
- A tool for the computer reads the same format, with the same code: `auris storage list` and
  `auris storage copy`, on a file or a card.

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
| Settings store | about 8.6 KiB | Measured in `storage-test` |
| Disk and volumes | about 1 KiB | Estimate |
| Files | 8 to 15 KiB | Estimate, to be measured early |

| Profile | Room for a volume in flash |
|---|---|
| Nano | Practically none. RAM and a few settings |
| Lite | Only what its program slots give up |
| Micro | None inside its 2 MiB today. The first board has 2 MiB more behind it |

## Steps

1. **Format and simulator.** The format in writing, and a disk on the computer that can cut the
   power at any write, wear out, and disappear. Done when: a trial shows the real code size.
2. **Disk and volumes** for RAM and flash, with the map. Done when: one program runs unchanged on
   both on the ESP32, and nothing outside its volume is ever written.
3. **Files.** Done when: the power is cut at every write and erase, and each file is whole
   afterwards.
4. **Encryption.** Done when: no content or name can be found on the disk, changed blocks and wrong
   keys are refused, and no nonce is used twice, also after power cuts.
5. **In the `auris` package:** the macros, typed settings, the tool for the computer, an example and
   documentation.
6. **Outside devices.** They need an SPI driver first, and a real device to test with.

## Decided on 27 December 2026

- Files and volumes, with our own file system.
- The style of the program code and of `[storage.<name>]`.
- Encryption is possible for each volume, and off by default.

## Still open

1. **Where is the data in Micro?** Proposed: behind the first 2 MiB, on boards that have more flash.
2. **Which key comes first?** Proposed: the program hands over the key, so every source in the table
   is possible, and Auris does not pretend that a key in flash is safe.
3. **Outside devices last?** Proposed: yes, but the format and `Disk` are tested for them from step 1.
