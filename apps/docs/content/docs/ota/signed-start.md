---
description: Let the bootloader start only programs that are signed with your key, turn that off again, and know what it does not stop.
branch: feature/secure-boot
code:
  - crates/boot/src/signed.rs
  - ports/esp32/chip/src/signed_start.rs
  - tools/cli/src/start_key.rs
  - tools/cli/src/flash.rs
  - tools/pack/src/signing.rs
---

# Signed start

Signed start is a switch in the Auris bootloader. While it is on, the bootloader starts only programs that are signed with your key. It is off by default, and you can turn it off again. It changes no fuse of the chip.

**It is not secure boot.** Whoever has the cable can replace the bootloader itself, and with it the switch. **It has not run on a real ESP32 yet**, only in tests on the computer and in Espressif's emulator.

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

This writes the usual bootloader. It works without the key, so the owner of a device can always bring it back.

Without `--signed-start`, `auris flash` reads the board first and leaves the switch as it is. If the board has signed start on with a key that this computer does not have, nothing is written, and the message says how to go on.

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

Updates need nothing extra. [`auris ota sign`](../cli/ota.md) builds the project, so the program in the release is signed for the start too. The update has [its own signature](updates.md) as before, with another key.

A signed program also starts on a device where signed start is off.

## What it does not stop

- **Somebody with the cable.** The ROM of the chip takes any bootloader over it.
- **A program that writes flash directly.** The updates, the settings and the crash records of Auris cannot reach the bootloader. But a program with `unsafe` code can write all of flash, so your own signed program has to be one that you trust.
- **An older version that you have signed.** It still starts. Only updates look at the [security epoch](updates.md#the-security-epoch).

Only the secure boot of the chip closes the first two. It is permanent, and Auris does not offer it. [The plan](../../../../../proposals/secure-boot.md) says what is missing.

## The key

The key is not encrypted. Whoever can read the file can sign programs for your devices, so keep it as you keep the [key for updates](../cli/ota.md#auris-ota-key). It is never overwritten or printed.

If you lose it, a device with signed start on takes no new program until you turn signed start off over the cable.

`auris` uses the program `openssl` of your computer for this key. macOS has one. On Windows, `auris start-key` stops with an error, as `auris ota key` does. Nobody has tried it on Linux.
