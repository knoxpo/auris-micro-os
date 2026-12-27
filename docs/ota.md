# Auris OTA

Auris OTA is the part of Auris for updates. Today it has the half that makes an update safe: a bootloader with two slots, that goes back when a new version fails.

**The transfer does not exist yet.** A device cannot receive an update from a phone or a network. Images are written over serial, and [`auris flash`](/auris-micro-os/docs/cli/flash.md) always writes to slot A. Images are not signed.

## What works

These were shown on the ESP32, with test images written to both slots over serial:

- A good image starts from slot A and from slot B, and confirms itself.
- An image with one flipped bit is refused.
- An update that hangs is rolled back.
- A version that panics during its trial is rolled back too.

## The pages

- [Bootloader and slots](/auris-micro-os/docs/ota/slots.md): what the bootloader checks before it starts a program
- [Trial, confirm and roll back](/auris-micro-os/docs/ota/trial.md): how a new version proves itself
- [Image format](/auris-micro-os/docs/ota/image-format.md): the bytes in flash

## One part for every chip

The decision about the slots is in the package `auris-boot`. It knows nothing about the chip, holds no `unsafe` code, and runs in tests on the computer. One test runs updates on simulated flash and cuts the power at every single write and erase. The ESP32 bootloader adds flash access and loading.
