---
description: Files and folders in flash or in RAM, with one API for both.
branch: main
code: [docs/storage-format.md, crates/fs/src/lib.rs, crates/auris/src/storage.rs, tools/board/src/storage.rs, examples/esp32/files/src/main.rs]
---

# Files

A program opens a file by its name, reads or writes it, and closes it, as on a computer. The files are in a **volume**, which is a named part of flash or of RAM. The code is the same for both.

## Add a volume

Each volume is a table in `auris.toml`. `auris build` then turns on the feature `storage` by itself:

```toml
[storage.data]
on = "flash"      # files that stay
size = "64 KiB"

[storage.scratch]
on = "ram"        # files that are gone after each start
size = "8 KiB"
```

| | `on = "flash"` | `on = "ram"` |
|---|---|---|
| Size | 32 to 2048 KiB, in steps of 4 | 4 to 256 KiB |
| Profiles | Micro, on a board with 4 MiB of flash | All |
| After a restart | The files are still there | Empty |

A name has up to 16 small letters, digits, `-` and `_`, and starts with a letter.

Not all of a volume is for files. Of 64 KiB in flash, about 50 KiB are free at the beginning.

## Use files

Write `auris::storage!();` once, at the top of `src/main.rs`. It makes the module `storage`. Do not write it in a library of the project too: the second one gets `Busy` for every volume in flash.

```rust
auris::storage!();
```

Then mount the volume by its name, and use it. This is from the example `examples/esp32/files`:

```rust
let data = storage::mount!(cx, "data")?;
let scratch = storage::mount!(cx, "scratch")?;
```

```rust
fn note(cx: &ThreadCx, disk: &Files) -> Result<(), Error> {
    let mut file = disk.open(cx, "starts.txt", Open::Append)?;
    file.write(b"started\n")?;
    file.close()
}
```

| To do this | Call |
|---|---|
| Write a whole small file, or replace it | `disk.put(cx, "a.txt", data)` |
| Read a whole small file | `disk.get(cx, "a.txt", &mut buf)` |
| Add to the end | `disk.append(cx, "a.txt", data)` |
| Work in parts | `disk.open(cx, "a.txt", how)` with `Open::Read`, `Open::Append` or `Open::Replace`, then `read`, `seek`, `write`, `sync` and `close` |
| Copy, also to another volume | `disk.copy(cx, "a.txt", &other, "b.txt")` |
| Move or rename | `disk.rename(cx, "a.txt", "docs/a.txt")` |
| Make a folder | `disk.create_dir(cx, "docs")` |
| Remove a file or an empty folder | `disk.remove(cx, "a.txt")` |
| List a folder, with `""` for the top one | `disk.list(cx, "docs")` |
| Size of a file, and free room | `disk.size(cx, "a.txt")`, `disk.space(cx)` |

A volume that is not in `auris.toml` does not compile, and the message lists those that are.

- **After a power cut**, a file has what it had at its last `sync` or `close`, and never a mix. A file that is dropped without `close` loses what came after the last `sync`.
- **Several threads** can use one volume. Each call waits for its turn. A file has one writer or several readers, otherwise there is `Busy`.
- **A call that writes to flash can take a while.** Sometimes erases are due, and a large log is brought together now and then.
- **If flash failed while mounting had to repair something** after a power cut, the files can only be read, and writing gives `ReadOnly`. `disk.is_read_only(cx)` tells. Mounting again tries once more.
- **A full volume** gives `Full`. You can still remove files.
- **The thread needs stack.** The deepest call takes about 3,200 bytes by calculation, beside what your own code needs. The example has 8,192.
- **Size:** files with all of their calls are about 16 KiB of code. Each volume takes about 1 KiB of RAM, and each open file about 430 bytes. A program without a volume has none of it.
- **Nothing is encrypted.** Whoever can read the flash can read every file, so no password belongs here.

## storage.lock

`auris build` writes the place of each volume in flash to `storage.lock`, beside `auris.toml`. **Keep this file in Git.** Devices that you have sold have their files at these places.

- A new volume goes behind the others.
- A volume cannot change its size or move. The build refuses that, because an update would lose the files.
- The place of a volume that you remove stays taken.
- A release, and any build with `--locked`, fails if a place is missing, and writes nothing. Run `auris build` once and commit the file.

While no device has files that matter, you can delete `storage.lock` and build again.

## In the shell

A program with the [shell](shell.md) can list eight commands for its files. They are there only if the program names them, and take about 3.5 KB of code:

```rust
use storage::{cat, cp, ls, mkdir, mv, rm, space, write};

shell::commands![ls, cat, write, cp, mv, rm, mkdir, space]
```

A path begins with the name of the volume:

```
lamp> space
data             51584 of 65536 bytes are free
scratch          not mounted by the program
lamp> write data/note.txt "two words"
lamp> ls data
       9 note.txt
  folder docs
lamp> mv data/note.txt data/docs/note.txt
lamp> cat data/docs/note.txt
two words
```

| Command | What it does |
|---|---|
| `ls <folder>` | Lists a folder, such as `data` or `data/docs` |
| `cat <file>` | Shows a file. Bytes that are no plain text appear as `\x1b` |
| `write <file> <text>` | Gives a file this text as its whole content |
| `cp <from> <to>` | Copies a file, also to another volume, over another file if there is one |
| `mv <from> <to>` | Moves or renames in one volume |
| `rm <path>` | Deletes a file or an empty folder. Nobody asks again |
| `mkdir <folder>` | Makes a folder |
| `space` | Lists the volumes, and how much is free |

- **They reach the volumes of `auris.toml` and nothing else:** no settings, no pairing keys and no program.
- **Only volumes that the program has mounted.** The shell never mounts one itself, because that could erase a volume that the program uses by position.
- **A file that the program has open** cannot be changed or removed. While `cat` shows a file, the program cannot write to it, and gets `Busy`.
- **If a command fails,** the files are as before.
- A line has at most 120 characters. For larger files, write a command of your own.
- In a signed release they are there like any command of your own, also with `commands = ["look"]`.

### The tree of names

With the [tree of names](shell.md#the-tree-of-names), the volumes are in `/mnt`. Give it the module `storage`, and take its `ls` and `cat` in place of those above:

```rust
auris::storage!();
auris::tree!(storage);

use storage::{cp, mkdir, mv, rm, space, write};
use tree::{cat, ls, stat};

shell::commands![ls, cat, stat, write, cp, mv, rm, mkdir, space]
```

`/mnt/data/note.txt` and `data/note.txt` are the same file, in every command. `stat` says whether it is a file or a folder, and how large it is.

## A volume that cannot be mounted

Flash that was never written counts as new, and mounting makes an empty volume. Auris never erases anything else by itself. If something else is there, `mount!` gives `Unknown`, and if the volume is broken, `Damaged`. To erase it and begin again:

```rust
let data = storage::volume!("data").format(cx)?;
```

## Without files

A volume can also be read and written by position. Erase before you write, in steps of 4 KiB in flash and 512 bytes in RAM:

```rust
let volume = storage::volume!("data");
volume.erase(cx, 0, 4096)?;
volume.write(cx, 0, &data)?;
volume.read(cx, 0, &mut buf)?;
```

Use one way or the other for a volume. What was written by position is no volume with files. Never mount such a volume: if only a few bytes near its start were ever written, it can look like a new one, and mounting would erase them.

## Not possible yet

- Encrypted volumes.
- Memory cards and other chips.
- Volumes in flash in Lite and Nano.
- Changing bytes in the middle of a file. `put` replaces all of it.
- Files from async tasks.
