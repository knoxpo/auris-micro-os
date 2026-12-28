# Bootloader and slots

The flash has two slots, A and B. Only the profile `nano` has [one](#one-slot). Each can hold a whole program. So a new version can be written while the old one stays complete.

In the profile `micro`:

| | Flash | Size |
|---|---|---|
| Slot choice | `0x010000` | Two sectors of 4 KiB |
| Slot A | `0x020000` | 896 KiB |
| Slot B | `0x100000` | 896 KiB |

The build allows a program 704 KiB. [Lite](/docs/boards/profiles.md#lite) has smaller slots at other addresses. The [memory map](/docs/boards/espressif/esp32-devkit-v1/memory.md) shows the rest of the flash.

## What the bootloader does

From reset to the program:

1. **Starts a watchdog**: 9 seconds. If anything hangs, the chip resets and tries again
2. **Chooses a slot**
   - [The rules](/docs/ota/trial.md): The version that was selected last, if it may start. Otherwise the one before it.
3. **Checks the image**: Before it starts, and the whole of it
   - Record: It must be complete, with a right checksum.
   - Target: An image for another chip, or for another profile, is never started.
   - SHA-256: It must match every byte of the program.
   - Addresses: Each part must go to memory that a program may use.
   - Signature: Only with [signed start](/docs/ota/signed-start.md), which is off by default.
4. **Loads the program**: Copies code and data to RAM, and maps the rest from flash
5. **Jumps to it**

It prints what it does. For version 0.1.0 after `auris flash`:

```text
Auris bootloader 0.0.0, number 1
slot A, version 0.1.0, Fallback
```

The [number](/docs/ota/recovery.md#the-number-of-the-bootloader) tells an update how old the bootloader is. The last word is the [reason](/docs/ota/trial.md#why-a-slot-starts).

## One slot

[Nano](/docs/boards/profiles.md#nano) has only slot A. The bootloader checks it in the same way, and starts it if everything is right. The reason is always `Fallback`. There is no trial, and no other version to go back to.

## If no slot can start

The bootloader waits for a new program on the serial line. [`auris ota recover`](/docs/ota/recovery.md) sends one. It is on the branch of phase 4, and works on the ESP32 in all four profiles.

[`auris flash`](/docs/cli/flash.md) always works too, because that part is in the ROM of the chip.
