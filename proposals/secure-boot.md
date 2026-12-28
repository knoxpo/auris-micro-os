# Proposal: signed start and the secure boot of the chip

Status: the software is built. It ran on the computer and in Espressif's emulator, and on no real
chip. Auris does not have secure boot, and nothing here turns it on for a real chip. In public, the
words stay "signed updates".

There are two layers with two names:

| | Signed start, layer 1 | Secure boot of the chip, layer 2 |
|---|---|---|
| Who checks | The Auris bootloader | The ROM of the chip |
| What is checked | The program | The bootloader |
| Where the key is | Built into the bootloader | A hash of it in fuses |
| On and off | At any time, over the cable | On once, and never off |
| Boards | Every board that Auris runs on | A chip from revision 3.0, given up for it |
| Stops a changed program | Yes | Only together with layer 1 |
| Stops a changed bootloader | No | Yes |

Layer 1 needs nothing of layer 2. Layer 2 later closes the way around layer 1 through a replaced bootloader.

One way stays open with both. The program is read twice from a flash chip of its own: once for the check, and
again to load and run it. Whoever can swap or imitate that chip in between, with wires on the board, can show the
signed program first and another one afterwards. Only flash encryption stops that, and the plan has none for v0.1.

## Like the switch in a computer

The BIOS of a computer has a switch for secure boot, and that is what signed start is: `auris flash
--signed-start on` and `off`. A computer can let its owner turn it off because the switch lives
in a chip that checks its own updates, and the owner proves by a password or by being there that they
may do so. The ESP32 has no such place. Whoever has the cable is its owner. So the switch is as
strong as the access to the cable, and no stronger, until fuses close that way.

## Where the switch and the key live

| | Built into the bootloader | A setting in flash |
|---|---|---|
| Turning it off | Write the other bootloader over the cable | Change the setting |
| Who can change it by the rules of Auris | Only `auris flash` | Whoever may write that place, so a program too, unless one more rule forbids it |
| A damaged place | The bootloader does not start at all | Is it on or off now? Either answer is bad |
| New code | A constant | A format, a place in four layouts, power cuts, a command |
| With layer 2 | The ROM signature covers the switch and the key | Neither is covered, so a way around stays |

**Chosen: built into the bootloader.** No update writes the bootloader, and the flash access that Auris
gives to updates and settings cannot reach it.

What code with direct access to flash can still do: everything. `RomFlash` and any `unsafe` code can write
over the bootloader, without a cable. Such code has to be in a program that is signed with the key,
so signed start keeps strangers out, and not the owner's own mistakes. Layer 2 stops that too,
because the ROM then refuses the changed bootloader.

## How a program is signed

```text
program | statement, 64 bytes | signature, 1216 bytes
```

- The statement has the same fields as the record of the program: target, layout, length, version and
  SHA-256. So a signature also says which version it is for, and on which layout.
- The signature is RSA-3072 with PSS and SHA-256, in the block that the ESP32 ROM knows from Secure Boot
  v2. It covers the hash of the statement.
- The record in flash covers all of it. So updates, recovery and the running program carry the
  signature along and need no change, and a signed program also starts with signed start off.

The project's key file is not needed to turn signed start off. If it is damaged, `auris flash --signed-start off`
says so and writes a program without a signature.

The bootloader hashes the program once, as before, and then asks the ROM of the chip to check the block. So
Auris has no RSA code of its own. The ROM has this function from revision 3.0. On an older one, the
bootloader with signed start refuses every program. Auris does not support those chips anyway.

Without the option, the bootloader and every program are the same to the byte as before.

## The software for layer 2

- The bootloader signed for the ROM: filled up to a whole 4 KiB, then the same kind of block in 4 KiB of its own.
  `auris-pack sign-bootloader` makes it, and refuses a bootloader without signed start. Otherwise the
  ROM would guard a bootloader that starts anything.
- `scripts/signed_start_test.sh` makes a file with fuses for the emulator. This is the only place with
  fuses. No program, script or command of Auris can write the fuses of a chip.

The `auris` command does not know layer 2. `auris flash` cannot write a bootloader that is signed for the ROM.

## What was shown

| | On the computer | In the emulator | On a chip |
|---|---|---|---|
| On, off, and on again | Yes | Yes | On and off again, in Micro |
| Signed starts. Unsigned, changed or another key is refused | Yes | Yes | Yes, in Micro |
| The same as an update, with the way back. Nano has one slot, so it has no updates | Yes | Micro and Lite | No |
| Whole updates with `auris ota install`, also one that is not signed for the start | No | Micro and Lite | No |
| Recovery refuses an unsigned program and takes a signed one | Yes | Yes | No |
| The power goes at every write of an update | Yes | No | No |
| The ROM starts a signed bootloader, and refuses six wrong ones | No | Yes | No |
| A bootloader signed for the ROM also starts on a chip without fuses | No | Yes | No |
| Both layers together | No | Yes | No |

The emulator ran all four layouts, except where the table says otherwise. On the computer, the rules ran in one
made-up layout with small slots, and the power cuts in those of Micro and both sizes of Lite. `crates/ota/tests/signed_start.rs`
has the cuts, for a signed update and for one that is not.

The emulator runs a copy of the ROM of the chip, but its hardware is simulated. The check of the ROM with
the real RSA hardware works on the ESP32, and is [too short to see](../benchmarks/signed-start-esp32.txt) in the time of a
start. These stay open until a chip has done them: a restart by
the watchdog in the middle of a check, what the cable can still do with secure boot on, and everything about
fuses. Nobody has tried to disturb the chip with its voltage or clock to get around a check, or to imitate its
flash chip.

## What cannot be undone on a real chip

A fuse is a bit that goes from 0 to 1 by a physical change. There is no way back, for anybody.

| Fuse | After it |
|---|---|
| Secure boot on | The ROM never again starts an unsigned bootloader |
| Hash of the key | This chip takes one key, for its whole life |
| Write protection of the hash | Nobody can damage the hash either |
| Read access of the hash stays | If it is closed by mistake, the ROM cannot check anything. The chip is lost |
| Lock on the setting that closes read access | Nobody can close it later either, by mistake or as an attack. No other key in the fuses can be hidden after it |
| Debug port and serial mode closed | Each is a choice of its own. Without the serial mode, no cable helps any more |

This is why it cannot be switched off again as in a computer. If it could, an attacker would do just that.
It also means: a lost key, a wrong hash or a bootloader with a mistake make the chip useless, and a
stolen key cannot be replaced.

After it, signed start can only be turned off with a bootloader that is signed for the ROM. `auris-pack` does
not sign one without signed start.

## Decisions

| Question | Recommendation |
|---|---|
| A second key, RSA beside the P-256 key of updates? | Yes. The ROM can only check RSA, so the check needs no new code. Updates stay as they are |
| `auris` calls the `openssl` of the computer? | Yes for now. It needs no new package. Before a normal release, decide on an RSA package, because Windows has no `openssl` |
| Plain `auris flash` leaves the switch as it is on the board? | Yes. Otherwise the first flash without the option turns it off unnoticed |
| Builds are signed as soon as the project has a start key? | Yes. An unsigned release for a device with signed start is hard to notice before it is refused |
| A limit of 36 KiB for the bootloader with signed start, in Micro and Lite? | Yes. It has 32,816 bytes, 48 more than our target. The chip takes 48 KiB. Nano has 29,760 bytes and stays below its 32 KiB |
| One RSA key for both layers, or two? | Two for a product: the one for the ROM is used rarely and stays offline. One is enough for tests |
| The bootloader refuses older signed programs? | Not now. It needs a counter that a program cannot turn back, which is fuses again |
| Who sets the fuses, and with what? | Open. Decide it with the second board on the table |

## The test on a second board

Not before this board may be lost. In this order, and it stops at the first surprise:

1. Mark the second board. Unplug every other one. Read its chip revision, which has to be 3.0 or newer, and
   note all its fuses. Decide whether this chip will ever need a key that programs cannot read, such as one for
   flash encryption. It has to be set and hidden before step 5 ends, because that is not possible later.
2. With no fuse changed: signed start on, off, and on again. Repeat everything from the emulator with it, in
   both slots, with recovery. Measure how long the check takes, and compare it with the 9 seconds of the
   watchdog. This part can be undone, so any board that may be erased will do.
3. With no fuse changed: write the bootloader that is signed for the ROM. It has to start as usual,
   because the ROM does not look at the signature yet.
4. Make the key for this board, and keep two copies in two places. Sign with each copy, and compare the hash
   that `auris-pack start-key` prints.
5. A second person reads the planned fuse values aloud from the list in the emulator test. Then the hash is
   set, read back and compared. Then it is protected against writing. That does not keep it readable, so the
   setting that could hide it is locked too, as Espressif does it. Then secure boot is turned on. The serial mode and the debug port stay open, so that the next steps are possible.
6. The signed bootloader starts the signed program. This is the signed start of U-05.
7. Write one after the other: an unsigned bootloader, one with a changed byte, and one with another key. The ROM has to
   refuse each, with its message on the serial line. This is the refused start of U-05. After each, the good one
   has to start again.
8. The same with programs, as updates, with a version that fails its trial, and with recovery.
9. Cut the power during an update. A whole signed program has to start.
10. Write down what the cable can still do, and decide about the serial mode and the debug port for products.
