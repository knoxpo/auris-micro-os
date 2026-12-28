# Auris OTA

Auris OTA is the part of Auris for updates. Its base is a bootloader with two slots, that goes back when a new version fails.

On the branch of phase 4, a device also takes signed updates:

- [Take an update](/docs/ota/updates.md) describes the part that checks and writes one. Its test passed on the ESP32 with the profiles `micro` and `lite`.
- [Updates over the cable](/docs/ota/cable.md) describes how one gets there with [`auris ota`](/docs/cli/ota.md). It passed on the ESP32 with `micro` and both sizes of `lite`.

**There is no transfer by radio.** A device cannot receive an update from a phone or a network. [`auris flash`](/docs/cli/flash.md) is not an update: it always writes to slot A, without a signature.

## What works

These were shown on the ESP32, with test images written to both slots over serial:

- A good image starts from slot A and from slot B, and confirms itself.
- An image with one flipped bit is refused.
- An update that hangs is rolled back.
- A version that panics during its trial is rolled back too.

## The pages

- [Bootloader and slots](/docs/ota/slots.md): what the bootloader checks before it starts a program
- [Trial, confirm and roll back](/docs/ota/trial.md): how a new version proves itself
- [Image format](/docs/ota/image-format.md): the bytes in flash
- [Take an update](/docs/ota/updates.md): how a signed update gets into the other slot
- [Updates over the cable](/docs/ota/cable.md): how a program takes one, and the messages on the line
- [Recovery over the cable](/docs/ota/recovery.md): what to do when no program can start
- [Signed start](/docs/ota/signed-start.md): a switch that lets the bootloader start only your own programs. Not tried on the ESP32 yet

## One part for every chip

The decision about the slots is in the package `auris-boot`. It knows nothing about the chip, holds no `unsafe` code, and runs in tests on the computer. One test runs updates on simulated flash and cuts the power at every single write and erase. The ESP32 bootloader adds flash access and loading.
