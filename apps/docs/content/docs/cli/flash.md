---
description: Write a program to the board, see what is replaced, and what stays.
branch: main
code: [tools/cli/src/flash.rs, tools/cli/src/board.rs, tools/pack/src/lib.rs]
---

# auris flash

```bash
auris flash --monitor
```

Builds the project, writes the program and the bootloader to the board, and restarts it.

| Option | Meaning |
|---|---|
| `--port <PORT>` | The [serial port](index.md#which-port) of the board |
| `--monitor` | Shows the output afterwards, as [`auris monitor`](monitor.md) does. Takes `--seconds`, `--until`, `--screen`, `--save` and `--log-texts` too |
| `--signed-start <on\|off>` | Turns [signed start](../ota/signed-start.md) on or off. Without it, it stays as it is on the board |
| `--no-build` | Writes the result of the last build |
| `--dry-run` | Builds, then shows what would be written and what stays. Does not open the port, and does not go with `--monitor` |
| `--locked` | As for [`auris build`](build.md) |
| `--json` | Prints the result as JSON |

## What it writes

```bash
auris flash --dry-run --no-build
```

```text
Dry run. This would write device 0.1.0 to /dev/cu.usbserial-0001, in this order
  0x020000 to 0x100000  program and its record, slot A
  0x001000 to 0x012000  bootloader and empty slot choice
Kept
  0x000000 to 0x001000  reserved
  0x012000 to 0x020000  radio calibration and factory data
  0x100000 to end       slot B, settings, crash records and the rest
```

The program goes to slot A, and the slot choice is empty afterwards. So the bootloader starts slot A. An update in slot B stays in flash but no longer starts.

Nothing beyond the flash of the [profile](../boards/profiles.md) is written. A project with the profile `lite` or `nano` has other addresses. [Nano](../boards/profiles.md#nano) has one slot and no slot choice.

The bootloader comes last, when a complete program is in place. The board restarts only after both.

## Signed start

Before it writes, `auris flash` reads the start of the bootloader on the board, to see whether [signed start](../ota/signed-start.md) is on there. It then stays on. If the project has a start key and there is no whole Auris bootloader on the board, as after a write that was stopped or on a new board, it writes nothing and asks for `--signed-start on` or `off`. With `--dry-run` it does not look, and shows the same places as always.

A program with the [shell](../sdk/shell.md) is written too, because development needs that. The result says that the shell is open to whoever has the cable. If the program is signed, there is a warning before anything is written.

## Another profile

Every profile, and each size of `lite`, has its own places in flash. If the board had another one before, `auris flash` replaces the bootloader and the program as usual, and the new program starts. But settings, calibration, factory data and crash records of the old one are not where the new one looks, and some of them are overwritten.

If the cable comes off after the first of the two writes, the old bootloader may find nothing to start. Run the command again. Tests on the computer cover every change between `micro`, both sizes of `lite` and `nano`. It has not been tried on the ESP32.

## If writing fails

`auris flash` tries three times, because the USB link sometimes breaks. If it still fails, the program on the board may be incomplete. Check the cable, hold the BOOT button of the board if it has one, and run the command again. The next complete write repairs everything. Until then, the bootloader does not start an incomplete program. With `nano` it then starts nothing, because there is no second slot.

## Without a new build

`--no-build` writes the last build only if it still fits the project: the same name, version, profile and size, target and copy of Auris, and no change to `flash.bin`. It does not notice that you have changed the program since. It names the tools that made that build if the [choice](tools.md) is another one now.
