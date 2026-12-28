---
description: What happens when no program on the device can start, and how to bring a new one over the cable.
branch: phase/4-ota-core
code:
  - crates/boot/src/recovery.rs
  - ports/esp32/bootloader/src/main.rs
  - tools/cli/src/recover.rs
  - scripts/recovery_test.sh
---

# Recovery over the cable

If no slot holds a program that can start, the bootloader waits for a new one on the serial line. Send it from the folder of the project:

```bash
auris ota recover
```

This builds the project and sends the program. The bootloader writes it to slot A, checks it and starts it. `--no-build` sends the last build. `--port` and `--locked` work as for [`auris flash`](../cli/flash.md).

| Exit code | Meaning |
|---|---|
| 0 | The bootloader has checked the program and starts it |
| 1 | The build failed, the project is for another profile, the bootloader refused the program, or you pressed Ctrl-C |
| 2 | Wrong usage, or an answer is missing |
| 3 | No bootloader waits, or it stopped answering |
| 4 | The program is over a [budget](../cli/build-report.md#budgets) |

With `--json`, the result has `name`, `version`, `port`, `bootloader`, `image_bytes` and `sent_bytes`. `bootloader` is [its number](#the-number-of-the-bootloader). `sent_bytes` is less than `image_bytes` if a part was there already. It can be more if the device restarted on the way, because some bytes are then sent twice.

It works in the emulator and on the ESP32, in all four profiles, with [these results](../../../../../benchmarks/device-health-and-recovery-esp32.txt). A real power cut during a recovery has not been tried.

## When it begins

Only if the bootloader has read every slot, and none holds a whole program for this device.

- It listens to nothing before that. So a device with a good program never gets here, whatever arrives on the line.
- A program that was rolled back or that crashes is still whole. The bootloader starts it if there is nothing better, and does not recover. Use `auris flash`.
- If flash cannot be read, nobody knows what the slots hold. The bootloader then writes nothing, restarts and looks again.

It prints this, and restarts after 9 seconds without a request:

```text
Auris bootloader 0.1.0-preview.1, number 1
no program can start, waiting for `auris ota recover`
```

Each restart checks the slots again. With two large programs that takes some seconds, in which it does not listen. It reads each slot only once, because the same 9 seconds hold for the check. On the ESP32, with the largest programs, the bootloader waits 4.2 seconds after the reset in Micro, 2.7 and 1.2 in the two sizes of Lite, and 0.6 in Nano. Only an undamaged request from the computer keeps the bootloader waiting longer. Noise does not.

## What it writes

Only slot A, in every profile. It never writes the bootloader, the slot choice, settings, factory data, crash records or slot B. A program that is too large, or is built for another profile, is refused before anything is erased.

```steps From the first request to the new program
# The computer asks who is there | The answer has the number of the bootloader and the flash layout
# The record of slot A is erased | From here on, nothing old can start by mistake
# * The computer compares each sector of 4 KiB | It sends only those that differ
# The bootloader reads the whole program back | Size, SHA-256, and whether it can be loaded
# It writes the record, and starts the program
```

The record comes last. So if the cable or the power goes on the way, half a program never starts. The bootloader waits again, and the same command sends only what is missing.

The line runs at 115,200 baud. By calculation, a program of 704 KiB takes a little over a minute.

## No signature

Recovery finds damage, but **it does not check who made the program**, unless [signed start](signed-start.md) is on. Anybody with the cable can send one. That can also be an older version, or one with a lower [security epoch](updates.md#the-security-epoch). The epoch in the settings stays, so if that program takes updates, it still refuses releases below it.

The reason is that a check here would protect nothing yet. The ROM of the chip also takes any program over the same cable, and can replace the bootloader itself. Only secure boot in the hardware ends that, and Auris does not have it. An update for a device that runs is always [signed](updates.md).

## If it does not help

If the bootloader itself is missing or damaged, nothing waits for `auris ota recover`. [`auris flash`](../cli/flash.md) works even then, because it uses the ROM of the chip. It needs the BOOT and reset lines of the board. Recovery needs only the serial line.

Recovery cannot help if a sector of slot A is worn out. The bootloader reads back what it writes, and the command says that the flash does not keep it. It never tries slot B, even if that is sound, to keep the bootloader small. `auris flash` writes slot A too, so the module has to be replaced.

## The number of the bootloader

Each bootloader has a number, now 1. It goes up when a program could need the change. A running program reads it from flash with `auris_chip_esp32::image::bootloader_number`. A bootloader from before that counts as 0.

A signed update can say which number it needs at least. A device with an older bootloader then refuses it before it writes anything. `auris ota sign` always writes 0, because no program needs a newer one so far.

## What is tested

Tests on the computer cut the power at every write and erase, take the cable away after every request, and damage requests and replies. The test for a whole device is `scripts/recovery_test.sh emulator`: it damages every slot, runs the real command, and checks that nothing outside slot A has changed. The damaged programs are as large as a program may be, and both slots were selected before, so the bootloader has the most to read. The emulator has no watchdog of this kind. The restart after 9 seconds was seen on the ESP32, with `scripts/recovery_test.sh board`.
