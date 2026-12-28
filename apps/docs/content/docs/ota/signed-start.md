---
description: Let the bootloader start only programs that are signed with your key, turn that off again, and know what it does not stop.
branch: phase/4-ota-core
code:
  - crates/boot/src/signed.rs
  - ports/esp32/chip/src/signed_start.rs
  - tools/cli/src/start_key.rs
  - tools/cli/src/flash.rs
  - tools/pack/src/signing.rs
---

# Signed start

Signed start is a switch in the Auris bootloader. While it is on, the bootloader starts only programs that are signed with your key. It is off by default, and you can turn it off again. It changes no fuse of the chip.

**It is not secure boot.** Whoever has the cable can replace the bootloader itself, and with it the switch. It works on the ESP32 in the profile `micro`, with [these results](../../../../../benchmarks/signed-start-esp32.txt). Updates and recovery with signed start on have only run in Espressif's emulator.

## Turn it on

```bash
auris start-key                   # once
auris flash --signed-start on
```

`auris start-key` makes a private RSA key in `~/.auris/keys/<project>.start.pem`. From then on, every build of the project on this computer is signed with it. That adds 1,280 bytes to the program.

`auris flash --signed-start on` writes the signed program first, and then a bootloader that has the public half of the key built in. Before it writes, it runs the check of that bootloader on the finished build. If the program would not start, nothing is written.

The bootloader then says so at every start:

```text
Auris bootloader 0.1.0-preview.1, number 1
signed start is on, key 0c5f85ec
slot A, version 0.1.0, Fallback
```

## Turn it off

```bash
auris flash --signed-start off
```

This writes the usual bootloader. It works without the key, and also with a key file that is damaged, so the owner of a device can always bring it back. The program is then not signed, and a warning says so if there is a key file.

Without `--signed-start`, `auris flash` reads the board first and leaves the switch as it is. If the board has signed start on with a key that this computer does not have, nothing is written, and the message says how to go on.

If a write was stopped, there may be no whole bootloader on the board, and then nothing says whether signed start was on. If the project has a start key, `auris flash` writes nothing in that case, and asks for `--signed-start on` or `off`. The same happens on a new board. After a write that failed, the message has the whole command for the next try.

## What is checked

Every way to a running program goes through the same check:

| Start | A program without the right signature |
|---|---|
| Slot A or slot B | Is refused, and the bootloader tries the other slot |
| An update on its first start | Is refused, and the old version starts |
| Going back to the old version | Starts only if that one is signed too |
| [Recovery over the cable](recovery.md) | Is refused, and `auris ota recover` says so |

The bootloader prints why it refuses a slot:

```text
slot A: not signed with this key, or changed since
```

Updates need nothing extra on the computer. [`auris ota sign`](../cli/ota.md) builds the project, so the program in the release is signed for the start too. The update has [its own signature](updates.md) as before, with another key. Whole updates over the cable to a device with signed start on have only run in the emulator.

A signed program also starts on a device where signed start is off.

## What it does not stop

- **Somebody with the cable.** The ROM of the chip takes any bootloader over it.
- **A program that writes flash directly.** The updates, the settings and the crash records of Auris cannot reach the bootloader. But a program with `unsafe` code can write all of flash, so your own signed program has to be one that you trust.
- **Somebody with wires on the flash chip.** The bootloader reads the program once to check it and again to start it. Whoever can swap or imitate the flash chip in between can start another program.
- **The shell in your own program.** Whoever has the cable can use the [shell](../sdk/shell.md), also with signed start on. `auris build` and `auris flash` warn of a signed program that has one, but they do not refuse it. Only `auris ota sign` does. Nano has no updates, so there the warning is all.
- **An older version that you have signed.** It still starts. Only updates look at the [security epoch](updates.md#the-security-epoch).

Only the secure boot of the chip closes the first two. It is permanent, and Auris does not offer it. The third, wires on the flash chip, stays open even then, because it needs flash encryption, which is not planned for v0.1. [The plan](../../../../../proposals/secure-boot.md) says what is missing.

## The key

The key is not encrypted. Whoever can read the file can sign programs for your devices, so keep it as you keep the [key for updates](../cli/ota.md#auris-ota-key). It is never overwritten or printed.

If you lose it, a device with signed start on takes no new program until you turn signed start off over the cable.

`auris` uses the program `openssl` of your computer for this key. macOS has one. On Windows, `auris start-key` stops with an error, as `auris ota key` does. Nobody has tried it on Linux.
