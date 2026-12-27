# Bootloader and slots

The flash has two slots, A and B. Each can hold a whole program. So a new version can be written while the old one stays complete.

| | Flash | Size |
|---|---|---|
| Slot choice | `0x010000` | Two sectors of 4 KiB |
| Slot A | `0x020000` | 896 KiB |
| Slot B | `0x100000` | 896 KiB |

The build allows a program 704 KiB. The [memory map](/auris-micro-os/docs/boards/espressif/esp32-devkit-v1/memory.md) shows the rest of the flash.

## What the bootloader does

From reset to the program:

1. **Starts a watchdog**: 9 seconds. If anything hangs, the chip resets and tries again
2. **Chooses a slot**
   - [The rules](/auris-micro-os/docs/ota/trial.md): The version that was selected last, if it may start. Otherwise the one before it.
3. **Checks the image**: Before it starts, and the whole of it
   - Record: It must be complete, with a right checksum.
   - Target: An image for another chip is never started.
   - SHA-256: It must match every byte of the program.
   - Addresses: Each part must go to memory that a program may use.
4. **Loads the program**: Copies code and data to RAM, and maps the rest from flash
5. **Jumps to it**

It prints what it does. For version 0.1.0 after `auris flash`:

```text
Auris bootloader 0.0.0
slot A, version 0.1.0, Fallback
```

The last word is the [reason](/auris-micro-os/docs/ota/trial.md#why-a-slot-starts).

## If no slot can start

The bootloader prints `cannot start: NothingToStart`, and the watchdog restarts the chip again and again. A new image over serial always works, because that part is in the ROM of the chip. Use [`auris flash`](/auris-micro-os/docs/cli/flash.md).
