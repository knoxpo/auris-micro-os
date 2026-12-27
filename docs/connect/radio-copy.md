# The radio copy

> The code on this page is finished on the branch phase/2-radio-contract, and is not in main yet.

`ports/esp32/radio` started as a copy of two packages of the esp-hal project, `esp-radio` 1.0.0-rc.0 and `esp-phy` 0.4.0. It is now changed heavily, and builds for Bluetooth on the hardware layer and the kernel of Auris.

**This page says only that it builds.** Starting the radio on the ESP32 is another item of the roadmap, and not finished.

The radio driver and what it stands on, from top to bottom:

- **Controller**: From Espressif, closed
   - libbtdm_app: The Bluetooth controller. There is no source code for it.
   - libphy: Starts and calibrates the analog part of the radio.
   - librtc: A few functions that the other two call.
   - libprintf: sprintf for the controller.
- **auris radio driver**: The changed copy
   - Callbacks: The functions that the closed libraries call, for memory, queues, semaphores and threads.
   - Packets: The way to and from the controller.
   - Calibration: Keeps what the radio measured. This part is new.
- **Kernel and ESP32 port**: Written for Auris, except the radio's power and clocks
   - [Threads and primitives](/auris-micro-os/docs/kernel/primitives.md): In place of Espressif's scheduler.
   - [Interrupts](/auris-micro-os/docs/boards/espressif/esp32-devkit-v1/interrupts.md): The libraries use lines that are kept for them.
   - [Random numbers](/auris-micro-os/docs/connect/random-numbers.md): For the libraries too.

## What is left from Espressif

One package, `esp-wifi-sys-esp32` 0.4.0. It brings the closed libraries and the types of their functions, and has no dependencies. `scripts/own_code.sh` and `auris build` refuse every other Espressif package. They refuse this one too, in a program without the radio driver.

The closed libraries take 120 KiB of a program.

Some more of the code comes from Espressif as source: the radio's power and clocks in the chip package, and a list of 279 addresses in the ROM, from `esp-rom-sys` 0.1.6.

## Licences

The two packages state `MIT OR Apache-2.0`, and the copy keeps that licence. Before a product or a release goes out, a person has to decide some open questions. For example, the closed libraries come without a licence text. The [list](https://github.com/knoxpo/auris-micro-os/blob/phase/2-radio-contract/ports/esp32/radio/ORIGIN.md) names all of them.
