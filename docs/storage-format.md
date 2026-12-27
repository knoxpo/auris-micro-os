# The format of a storage volume

This is version 1 of what `crates/fs` writes to a disk. It is exact enough to write another
reader. All numbers are little endian. "Must" is for writers. A reader refuses what breaks it.

Tested on a computer only, with a simulated disk that loses its power. Nothing of it has run on the
ESP32 yet.

## In short

- A volume is a row of equal **blocks**. A block is a row of equal **units**.
- One **log** holds a record for each file and folder. Large files have blocks of their own, and the
  record says which.
- Each change adds records to the log. Its last unit makes the change valid, all of it or nothing.
- When the log is long, what still counts is written to a new log in other blocks, and the old one is
  made useless. So no block has a fixed job, and no block wears out before the others.

There is no tree. The proposal had a sorted tree behind the log. Up to 2 MiB and a few hundred files,
the log alone keeps the same promises with less code. The price is time: a call reads the log to
find a name. "Large disks" below says what has to come for more.

## Sizes

| | |
|---|---|
| Unit, `U` | The largest of 256, the write unit and the read unit of the disk. A power of two. This code can do 256, and 512 with the feature `large-units` |
| Block | The erase unit of the disk, but at least two units. A power of two, at most 2 MiB |
| Blocks | 8 to 1,024. Bytes behind the last whole block are not used |
| Marks | Used if the disk has to erase before it writes, and can write 4 bytes alone. Flash: yes, and the RAM disk of `crates/fs`, which keeps the rules of flash. Cards: no |

Units count from 0 at the start of the volume, through all blocks.

## A unit

| Bytes | What |
|---|---|
| 0 to `U` - 9 | Content. `C` = `U` - 8 bytes, so 248 with 256 |
| `U` - 8 to `U` - 5 | CRC-32 |
| `U` - 4 to `U` - 1 | The mark, if marks are used. Else zeros |

**The CRC** is the usual CRC-32 of zip files (polynomial `EDB88320` reflected, start and end
inverted). It covers, in this order: the tag as `u32`, the number of the unit as `u32`, the content.
The tag of a log unit is the number of its log. The tag of a unit of a file is `FFFF0000` + the
number of the file. So an old unit, or one in the wrong place, does not pass.

**The mark** says that the unit was complete once. A writer writes the unit without it, then waits for
the disk (`sync`), then writes four zero bytes there. Before, they are `FF`. A reader takes a mark
as set if at least 16 of its 32 bits are 0. Only log units need a mark. Units of files leave it `FF`.

## The log

A log starts in the first unit of a block. It goes through the units of that block, and then to the
first unit of the block that the link names.

The content of a log unit:

| Bytes | What |
|---|---|
| 0 to `C` - 2, or to `C` - 4 in the last unit of a block | Records |
| `C` - 3 and `C` - 2, only in the last unit of a block | Link: the number of the next block. `FFFF`: there is none, and the log must move before the next change |
| `C` - 1 | 1 if a change ends with this unit, else 0. A reader takes all but 0 as 1 |

A record may go on in the next unit, at any byte. After the last record of a change, the rest of the
unit is zero. So where a record would start, a zero byte means: go on in the next unit.

### The head

The first 32 bytes of the first unit of a log:

| Byte | What |
|---|---|
| 0 to 3 | `AUFS` |
| 4 | Version, 1 |
| 5 | Unit, as a power of two |
| 6 | Block, as a power of two |
| 7 | 1 if marks are used, else 0 |
| 8 to 11 | Number of this log. From 1 to `FFFEFFFF`. The higher number is the newer log |
| 12 to 15 | Number of blocks |
| 16 and 17 | Abilities that a reader may ignore |
| 18 and 19 | Abilities that allow only reading, if the reader does not know them |
| 20 and 21 | Abilities that the reader must refuse, if it does not know them |
| 22 | Cipher. 0: none |
| 23 | Length of the head, 32 |
| 24 to 31 | Zero |

Version 1 knows no abilities. All are 0. A reader looks at the head in this order: version and bytes
20 and 21, then cipher and length, then sizes, then bytes 18 and 19.

### A record

| Byte | What |
|---|---|
| 0 | Kind. 1: file. 2: folder. 3: removed |
| 1 | Length of the name |
| 2 and 3 | Number of the file or folder, never 0 |
| 4 and 5 | Number of the folder that it is in. 0: the top |
| 6 and 7 | Length of everything after these 12 bytes |
| 8 to 11 | Size of the file in bytes. 0 for a folder |
| 12 on | The name, then the extents, then the tail |

- **Name:** 1 to 64 bytes of UTF-8, without `/`, and not `.` or `..`. Capital letters count. Two
  things in one folder must not have the same name.
- **Extents:** where the whole units of the file are, each 4 bytes: first block, number of blocks.
  At most 32. A file has size / `C` whole units, rounded down. They fill the blocks in order. The
  extents have exactly as many blocks as that needs.
- **Tail:** the last size modulo `C` bytes of the file, in the record itself. So a file below `C`
  bytes takes no block.
- **Removed:** has only its number. The rest is 0.
- Kinds from `80` on are for later. A reader skips them, and they are lost when the log moves.
  A reader refuses all other kinds.

A record replaces all earlier ones with the same number. The records that count when the log ends are
the content of the volume. Each block belongs to one file or to the log, never to two.

A log must not have more than 64 records after its first change. The first change can hold any number.

## How a change becomes valid

1. The new data of the file goes to free blocks, or behind what is valid in its last block. Then
   `sync`.
2. The records go to the end of the log, as one change. Each unit is followed by a `sync`, and by its
   mark if marks are used.
3. A last `sync`. Now the change is valid, and the call returns.
4. Only now the old blocks of the file count as free.

A move of a file with replacing is one change with two records: `removed` for the old file, and the
new name.

**When the log moves,** a new log is written with a number that is higher than any on the disk. Its
first change holds everything that counts, and the change that was asked for. When it is complete, the
content and the CRC of the old log's first unit are overwritten with zeros. If the power goes between
the two, both logs are complete, and the higher number wins.

The log must move when its last link is `FFFF`, and before it gets more than 64 records. This writer
also moves it before the first change after each mount, after a failed change, and when it needs one
more block but is already twice as long as after its last move.

## Reading a volume

1. Look at the first unit of each block. A log starts there if it has `AUFS`, a good CRC with its own
   number as tag, and a number below `FFFF0000`.
2. Take the highest number. Look at the head.
3. Read its units in order. Stop at the first one that is not good.
   - It has its mark: the volume was whole and is **damaged**. Stop with an error. Never go back to an
     older state.
   - It has no mark: a write was cut. What came before it counts.
4. The log ends with the last unit that has byte `C` - 1 set. If there is none, this log was never
   finished. Take the next lower number.
5. Refuse a block that comes twice, or that is behind the end.

Without marks, damage in the log looks like a cut. The last change before it counts then, and newer
ones are lost without an error. A disk without marks should check its own data, as cards do.

If there is no log at all: everything `FF` is a **blank** disk. It is also blank if only the very first
unit has something in it, and that is the start of a `format` that was cut. All else is unknown.
Nothing is ever formatted without being asked.

## After a power cut

Cells that were cut can read differently each time. So a writer must do this at the start, before
anything else:

- A log unit without a complete mark, that counts, is written again with the same content, and gets
  its mark again.
- A half written unit behind the end is overwritten with zeros.
- All other logs are made useless, as after a move.
- Nothing is added to the old log or to a block of a file that an earlier start was filling. The log
  moves, and the last block of the file is copied.

If one of these fails, the volume can only be read.

After an ordinary end, mounting writes nothing.

## What the disk has to do

- `write` only sets bits to 0 on a disk that erases. Overwriting with zeros is always possible.
- After `erase`, nothing of the old content can be read, also on disks that can write without it.
- After `sync`, everything before it is kept. Before it, writes may reach the disk in any order.
- The smallest write is at most a unit.

Each write is read back. A block that does not keep its content is not used again until the next mount.

## Encryption, later

Only its place is fixed. Version 1 writes no encrypted volume, and answers `Encrypted` when it finds one.

- The cipher number in the head says which cipher is used.
- The head gets longer: 16 bytes for a random number of the volume, and 52 for the key slot. This
  slot holds the random key of the volume, locked with the key of the program. So 100 bytes in all.
- Each unit has 16 bytes of proof in place of the 4 of the CRC, so `C` is 12 smaller. The mark stays.
- Each extent has 8 bytes of proof behind it, so 12 in all. With it, a single older block is refused.
  This is one proof for each extent, not for each unit.
- The head stays readable. Names, contents and exact sizes are inside.

How the proof of an extent is calculated is not decided yet. It has to work without reading the
whole extent for each small read. That may still change this part.

## Large disks, later

Up to 1,024 blocks, a map of all blocks fits in 128 bytes of RAM. For more, these have to come, as new
kinds of records with a mark that old readers refuse:

- Numbers of 32 bits for blocks and files, and of 64 bits for sizes.
- A sorted tree of the names, so that a call does not read everything.
- A map of the free blocks on the disk.
- A known place that says where the log is, so that a mount does not look at each block.
- Extents outside the record, for files in many pieces.

## Limits of version 1

| | |
|---|---|
| Volume | 8 to 1,024 blocks. With the 4 KiB blocks of flash: 32 KiB to 4 MiB |
| Files and folders | Numbers up to 65,535. In practice a few hundred, because each call reads the log |
| Name | 64 bytes. Folders in folders: no limit |
| Pieces of a file | 32. In a volume with many holes, `Full` can come before the room is used up |
| Size of a file | Below 4 GiB, so the volume decides |

Damage in the log, while a mark says it was whole, makes the whole volume `Damaged`. There is only one
copy of the log. Damage in a file is found when that part is read. It does not hurt the others.
