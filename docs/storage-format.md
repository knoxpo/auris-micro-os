# The format of a storage volume

This is version 1 of what `crates/fs` writes to a disk. It is exact enough to write another
reader. All numbers are little endian. "Must" is for writers. "What a reader checks" says which of
these rules a reader can rely on.

Tested on a computer, with a simulated disk that loses its power at every write and erase. On the
ESP32, `volume-test` uses it in RAM and in flash, also with resets at random moments. Nobody has cut
the real power there yet. "Times on the ESP32" below has what it measured.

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
| Blocks | At least 8. This code can do up to 512, and answers `TooLarge` to more. Bytes behind the last whole block are not used |
| Marks | Used if the disk has to erase before it writes. Flash: yes, and the RAM disk of `crates/fs`, which keeps the rules of flash. Cards: no |

A disk that erases must be able to write 4 bytes alone, because of the marks. Flash that can only be
written in larger pieces is refused with `Unsupported`: a cut there could not be repaired.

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
| `C` - 1 | Bit 0: a change ends with this unit. Bit 1: this is the first unit of a log. The other bits are 0 |

A record may go on in the next unit, at any byte. After the last record of a change, the rest of the
unit is zero. So where a record would start, a zero byte means: go on in the next unit.

Bit 1 is there because the end of a file lies in a record as it is. At the start of a block it could
look like the start of a log. No record reaches byte `C` - 1, so no content can set the bit.

### The head

The first 32 bytes of the first unit of a log:

| Byte | What |
|---|---|
| 0 to 3 | `AUFS` |
| 4 | Version, 1 |
| 5 | Unit, as a power of two |
| 6 | Block, as a power of two |
| 7 | 1 if marks are used, else 0 |
| 8 to 11 | Number of this log. From 1 to `FFFEFFFF`. The higher number is the newer log. At the end, each change that needs a new log fails with `Full`, and only a new `format` starts from 1 again. Normal use never gets there |
| 12 to 15 | Number of blocks |
| 16 and 17 | Abilities that a reader may ignore |
| 18 and 19 | Abilities that allow only reading, if the reader does not know them |
| 20 and 21 | Abilities that the reader must refuse, if it does not know them |
| 22 | Cipher. 0: none |
| 23 | Length of the head, 32 |
| 24 to 31 | Zero |

Version 1 knows no abilities. All are 0. A reader looks at the head in this order: version and bytes
20 and 21, then cipher and length, then sizes, then bytes 18 and 19. A longer head without a cipher
is `Unsupported`.

**In every version, also with a cipher,** the first unit of a log has bit 1 in byte `C` - 1 and the
plain CRC at `U` - 8, with `C` = `U` - 8, and the number of the log as its tag. Without that, a
version 1 reader takes the volume for damaged, and not for a newer or an encrypted one.

A writer sets the bits of abilities that it does not know to 0 when it moves the log.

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
  At most 32: more need a mark in bytes 20 and 21, because this version answers `Damaged`. A file has size / `C` whole units, rounded down. They fill the blocks in order. The
  extents have exactly as many blocks as that needs.
- **Tail:** the last size modulo `C` bytes of the file, in the record itself. So a file below `C`
  bytes takes no block.
- **Removed:** has only its number. The rest is 0.
- Kinds from `80` on are for later. A reader skips them, whatever number they have. Such a record
  never replaces a file for it, but counts as one of the 64 records below. They are lost when the
  log moves. A reader refuses all other kinds.

A record replaces all earlier ones with the same number. The records that count when the log ends are
the content of the volume. Each block belongs to one file or to the log, never to two.

A log must not have more than 64 records after its first change. The first change can hold any number,
but each file or folder only once.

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

1. Look at the first unit of each block. A log starts there if it has `AUFS`, bit 1 in byte `C` - 1,
   a good CRC with its own number as tag, and a number below `FFFF0000`.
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

### What a reader checks

`crates/fs` checks each unit that it reads, the head, the kinds of records, the length of names, the
extents, that no block is used twice, and the number of records after the first change. It does not
check these rules, and only a volume that somebody made can break them:

- Names with `/`, `.` or `..`, that are not UTF-8, or that come twice in a folder. The list shows
  them.
- A folder that does not exist. What is in it cannot be found, and keeps its room.
- A number that comes twice in the first change. So a folder can be inside itself, and a program that
  walks through all folders has to stop when a number comes twice.

`tools/volume` refuses such names and numbers.

## After a power cut

Cells that were cut can read differently each time. So a writer must do this at the start, before
anything else:

- A log unit without a complete mark, that counts, is written again with the same content, and gets
  its mark again.
- A half written unit behind the end is overwritten with zeros.
- All other logs are made useless, as after a move. Also a first unit that is only half written: it
  may read as good at another time, and would have the number that the next log gets. A writer finds
  it by its first 4 bytes, which have a 1 wherever `AUFS` has one, in a block that is not in use.
- Nothing is added to the old log or to a block of a file that an earlier start was filling. The log
  moves, and the last block of the file is copied.

If the disk reports an error in one of these, the mount goes on, but the volume can only be read, and
nothing in it changes until the next mount. If the unit without a complete mark could not be written
again, the change that it ends does not count, because it may read differently later. Nobody was told
that this change was kept. A unit counts all the same if most bits of its mark are set: then the mark
is only old.

After an ordinary end, mounting writes nothing. There is one exception: a free block with the rest of
an old file that starts like such a unit, with `FFFFFFFF` for example. Its first unit is overwritten
once.

A cut leaves the old or the new state. One case goes back further than that: the power goes after a
new log is complete and before the old one is useless, **and** the first unit of the new log is
damaged at the same time. Then the old log counts, without an error, and the last change is lost.

## What the disk has to do

- `write` only sets bits to 0 on a disk that erases. Overwriting with zeros is always possible.
- After `erase`, nothing of the old content can be read, also on disks that can write without it. On
  a disk that erases, this writer looks at the block afterwards, and leaves it out if it is not blank.
- On a disk without marks, a unit that was cut has to read the same each time, or give an error. Cards
  write whole sectors with a check of their own, so this fits them. It was not tested with a card.
- After `sync`, everything before it is kept. Before it, writes may reach the disk in any order.
- The smallest write is at most a unit.

Each write is read back. A block that does not keep its content is not used again until the next mount.
A bit that reads right then and wrong later is only found when that part is read. The disk does not
note which blocks are bad, so each mount has to find them again.

**Room for the log.** To delete, the log has to move, and that needs free blocks that work. So this
writer keeps back as many blocks as the log has, and one more. If fewer than 16 more than that are
free, it also tests them before a file or the log takes another block: it erases a block, looks whether
it is empty, writes zeros over it, and reads them back. A block that works is
tested once in a mount. So with up to 16 bad blocks among the free ones, a full volume can still
delete, also after more mounts. With more than 16 this is not sure, and also not if blocks go bad
after their test. Then delete can answer `Full` for good, but everything can still be read.

## Encryption, later

Only its place is fixed. Version 1 writes no encrypted volume, and answers `Encrypted` when it finds one.

- The cipher number in the head says which cipher is used.
- The head gets longer: 16 bytes for a random number of the volume, and 52 for the key slot. This
  slot holds the random key of the volume, locked with the key of the program. So 100 bytes in all.
- Each unit has 16 bytes of proof in place of the 4 of the CRC, so `C` is 12 smaller. The mark stays.
  The first unit of a log keeps its CRC too, and has the proof in front of byte `C` - 1. So a reader
  without the cipher knows what it is.
- Each extent has a birth number behind it: 8 random bytes, so 12 in all. The proof of each unit of a
  file also covers this number, the number of the file and the number of the unit. So each unit can
  be checked alone, and an old one from an earlier life of the block is refused.
- For that, a block must never come back to an extent with an old birth number. So when the last block
  of an extent is taken away, nothing is added to this extent any more. The next block starts a new
  one, with a new number.
- The head stays readable. Names, contents and exact sizes are inside.
- Making the newest units of the log blank gives an older state, as a cut does. So the number that a
  mount returns has to count each change, and not only the logs.

This is a plan. Nothing of it is built or tested. A first trial of the cipher has to confirm it before
a device keeps encrypted data.

## Large disks, later

Up to 512 blocks, a map of all blocks fits in 64 bytes of RAM. For more, these have to come, as new
kinds of records with a mark that old readers refuse:

- Numbers of 32 bits for blocks and files, and of 64 bits for sizes.
- A sorted tree of the names, so that a call does not read everything.
- A map of the free blocks on the disk.
- A known place that says where the log is, so that a mount does not look at each block.
- Extents outside the record, for files in many pieces.
- Another tag for units of files: `FFFF0000` + the number has no room for 32 bits. And the number of a
  unit in the CRC has 32 bits, which ends at 1 TiB with units of 256.
- A link with more than 16 bits.

So a volume for large disks is a new kind of volume. An old reader refuses it, and cannot read a part.

## Limits of version 1

| | |
|---|---|
| Volume | 8 to 512 blocks. With the 4 KiB blocks of flash: 32 KiB to 2 MiB |
| Files and folders | Numbers up to 65,535. In practice a few hundred, because each call reads the log |
| Lists | Each entry reads the log twice. On the simulated disk, with files of 100 bytes: 8,009 reads of 256 bytes to list 100 files, and 31,046 for 200 |
| Name | 64 bytes. Folders in folders: no limit |
| Pieces of a file | 32. In a volume with many holes, `Full` can come before the room is used up, if much is added at once. See below |
| Size of a file | Below 4 GiB, so the volume decides |

**A file that grows over many starts** gets a new piece at each start that adds more than a block,
because the last block is copied. This is no rule of the format, only a way to write. When a file has
more than 24 pieces and something is added, this writer first brings pieces together:

- It takes two neighbouring pieces. The second one is copied behind the first one, as far as there is
  room, or both go to a free place. It chooses what copies the fewest blocks.
- Then it adds a record of the same file with the new places. So a cut leaves the old places or the new
  ones, always with the same content, and the old blocks are free again at once.
- It does this up to four times in a call, and once more for each bad block that it meets. So a call
  has an end, and needs no room for a second copy of the file. But the work grows with the size of the
  pieces: each time, up to both of them are copied.
  With 30 pieces of 12 blocks, and one used block between them, adding one byte took 36 erases and
  577 writes, on 2 MiB with blocks of 4 KiB. There is no fixed limit in this version.

On a simulated disk of 2 MiB, a file that got 5,000 bytes after each start was `Full` after 32 starts
before, with 92 % of the room free. Now it was `Full` after 403 starts, at 2,015,000 bytes, with 0.1 %
free. With 300 bytes each, it was 6,720 starts and 2,016,000 bytes. With up to 7 files that grow in
turn, and other sizes, at most 0.8 % of the room was left, and one start erased at most 28 blocks. On
smaller disks of 90 to 200 blocks, with random cuts, up to 3.4 % was left. With up to six bad blocks as
well, it was 6 % on average, and 11 % in the worst of about 720 trials.

What stays: a single call, or several without a `sync` between them, that needs more than about 8 new
pieces can be `Full` early. And a piece with a damaged unit is not copied, so such a file can still
reach 32 pieces.

A unit of 512 bytes is only known from the disk. If a reader takes a volume with such units for one
with 256, it answers `Damaged`.

Damage in the log, while a mark says it was whole, makes the whole volume `Damaged`. There is only one
copy of the log. Damage in a file is found when that part is read. It does not hurt the others.

## Times on the ESP32

In flash, by `volume-test`. [All numbers](../benchmarks/volume-test-esp32.txt). Where nothing else is
said, on a volume of 2 MiB with 512 blocks.

| | Typical | Longest |
|---|---|---|
| Format | 88 ms | 90 ms |
| Mount, empty or with 330 KB in two files | 60 ms | 61 ms |
| Mount 256 KiB, with five files and a folder | 13 ms | 25 ms |
| Append 100 bytes | 8 ms | 44 ms |
| Append 5,000 bytes, the first one after a mount | 164 ms | 271 ms, which also brought pieces together |
| Append 1 byte to 30 pieces of 48 KiB | | 1.23 s, for 26 sectors erased or completed |

While the chip erases a sector, nothing else runs, except for interrupt handlers in RAM. That took up
to 29 ms at a time. A more urgent thread waited as long, and no longer, because it runs between two
sectors or pages. A less urgent thread only runs when the thread with the files pauses, once for each
sector that was erased or completed. It waited up to 183 ms.
