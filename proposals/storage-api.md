# Proposal: one storage API

Status: first draft, 27 December 2026. Nothing here is built. The names can still change.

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
    fn info(&self) -> DiskInfo; // size, read, write and erase units, keeps data or not
    fn read(&mut self, at: u32, buf: &mut [u8]) -> Result<(), Self::Error>;
    fn write(&mut self, at: u32, data: &[u8]) -> Result<(), Self::Error>;
    fn erase(&mut self, at: u32, length: u32) -> Result<(), Self::Error>;
    fn sync(&mut self) -> Result<(), Self::Error>;
}
```

Two come with Auris: the chip's own flash, and a part of RAM. An outside chip could be added later
with the same five functions, and no program would change.

## 2. Volumes: raw access by position

Volumes are named in the project, so no program holds a flash address:

```toml
[storage.data]
on = "flash"
size = "256 KiB"

[storage.scratch]
on = "ram"
size = "8 KiB"
```

```rust
let volume = storage::volume!("data");
volume.read(cx, 0, &mut buf)?;
volume.erase(cx, 0, 4096)?;
volume.write(cx, 0, &data)?;
```

The build refuses volumes that overlap, that do not fit, or that touch the program, the bootloader
or the system's own parts. A name that does not exist does not compile.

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
- **First version:** names in one level, without folders.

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

1. **Disk and volumes**, for flash and RAM. Done when: one program runs unchanged on both, in tests
   on the computer and on the ESP32, and nothing outside the volume is ever written.
2. **Files**, first measured as a small trial. Done when: tests cut the power at every write and
   erase, and each file is whole afterwards.
3. **Settings with types**, on the store that exists.
4. **All of it in the `auris` package**, with a page of documentation and an example.

## Questions

1. **Files or only volumes?** Proposed: both, with files as a part that a program can leave out.
2. **Our own file system or a known one?** littlefs is known and tested, but it is C code from
   outside. Proposed: our own small one, as for the kernel and the bootloader.
3. **Where is the data in Micro?** Proposed: behind the first 2 MiB, on boards that have more flash.
   The alternative is smaller program slots.
