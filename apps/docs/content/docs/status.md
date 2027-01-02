---
description: Which parts are finished, on which branch they are, and what is still open.
branch: main
code: [docs/roadmap.md, docs/branches.md]
---

# Where the project stands

The checklist of all phases is the [roadmap](../../../../docs/roadmap.md). It ticks an item only when a test has shown it. This page is a summary from 1 January 2027.

| Phase | State | Where |
|---|---|---|
| M0 Facts | Done, 6 of 6 items | `main` |
| M1 Kernel | All 8 items done. One of three points to leave the phase is open | `main` |
| M2 Radio contract | Done, 6 of 6 items | `main` |
| M3 Boards and SDK | 7 of 11 items done, the other 4 partly | `main` |
| M4 Auris OTA core | 9 of 13 items done, 2 partly. Two need a second board | `main` |
| Nano and Lite | 5 of 6 items done. Both run on the ESP32 | `main` |
| M5 Packages and power | 10 of 19 items done, the other 9 partly | `main` |
| [M6 Connect, over Bluetooth](#m6-connect-over-bluetooth) | Started, 1 of 9 items done | `main` |
| [M7 Updates over Bluetooth](#m7-updates-over-bluetooth) | Not started, 8 items | |
| [AR Application runtime](#ar-application-runtime) | Not started, 13 items | |
| [M8 Release v0.1](#m8-release-v01) | Not started, 10 items | |
| [MP Micro Plus and Edge](#mp-micro-plus-and-edge) | Not started, 6 items. After v0.1 | |
| [AE Application ecosystem](#ae-application-ecosystem) | Not started, 9 items. After v0.1 | |
| [M9 Connect, beyond Bluetooth](#m9-connect-beyond-bluetooth) | Not started, 7 items. After v0.1 | |
| [M10 Updates for many devices](#m10-updates-for-many-devices) | Not started, 5 items. After v0.1 | |

A page about something that is finished on a phase branch, but not in `main` yet, says so at its top.

## Still open in the kernel phase

The kernel tests pass on the computer and on the board. In the emulator, 11 tests are skipped that cannot work there, 5 of them in the kernel test itself. All 11 pass on the board. That includes two new tests, of very short waits and of deadlines that are ages away.

Before commit `737a9ca` of 29 December 2026, the kernel test could pass although some things did not work, such as a thread switch after an interrupt. Those runs have 26 or 28 checks on the board, and the corrected test has 29. It was repaired, and [passed on the ESP32](../../../../benchmarks/kernel-test-switches-esp32.txt).

The stress test found no fault in a run of 1,800 seconds. The 24-hour run that the roadmap asks for has not been done yet.

## Done in the radio phase

An iPhone paired with the [`bluetooth` example](connect/first-connection.md) on the ESP32, and stayed connected for an hour. These parts are new:

- [Async tasks](kernel/async-tasks.md) in a kernel thread
- [The Bluetooth host](connect/host.md), and the package that connects it to a radio
- [The radio driver](connect/radio-copy.md) of the ESP32, with closed libraries from Espressif inside
- [Measured](connect/measured.md) size, memory and start time

## In the update phase

| Item | State |
|---|---|
| [Flash driver](boards/espressif/esp32-devkit-v1/index.md) | Done |
| [Supervisor](sdk/supervisor.md) | Done |
| [Recovery](ota/recovery.md) in the bootloader | Done |
| Recovery with every slot damaged, U-04 | Done, in all four profiles |
| [Signing](cli/ota.md) | Works. Missing: a key that is kept in hardware |
| [Update](ota/updates.md), also [over the cable](ota/cable.md) | Works on the ESP32, also after [real power cuts](../../../../benchmarks/power-cuts-and-clock-esp32.txt) |
| [Settings](../../../../docs/storage.md) | Work on the ESP32. They were good after real power cuts. The `auris` package does not offer them to programs yet, and only the security epoch uses them |
| Diagnostics | Done. [Crash records](kernel/crash-records.md) and the [compact log](sdk/log.md) work on the ESP32 |
| Power cuts at 11 points | Simulated on the computer. On the ESP32 in `micro`, [6 real cuts](../../../../benchmarks/power-cuts-and-clock-esp32.txt) at four stages passed, and [7 more](../../../../benchmarks/power-pulls-at-points-esp32.txt), each at [a point of its own](contributing/scripts.md#a-stop-at-each-of-the-11-points). Missing: many cuts at each point |
| Release format, resume, trial and going back, O0 to O2 and O5 | Work on the ESP32. A program that also asks the [power service](sdk/power.md) passes on the ESP32, with a made-up voltage. Missing: a real battery |
| [Signed start](ota/signed-start.md), a switch in our bootloader | Works on the ESP32 in Micro. Missing there: updates and recovery with it on, Lite and Nano |
| Secure boot of the chip | Not finished. [The software](../../../../proposals/secure-boot.md) works in the emulator. It needs a second board |
| A signed start and a refused start on a chip, U-05 | Shown with signed start. Secure boot of the chip needs a second board |

## Still open in the boards phase

[Board files](boards/board-files.md), their [checks](boards/checks.md), the [board module](sdk/board-module.md) and the [build report](cli/build-report.md) are done. These are partly done:

| What | Works | Missing |
|---|---|---|
| The [decorators](sdk/package.md#threads) `auris::main`, `auris::thread` and `auris::task` | Tests on the computer, and programs in the emulator and [on the ESP32](../../../../benchmarks/decorators-esp32.txt) | A try of completion in an editor, and a phone that connects to `bluetooth` since it is written with them |
| I2C and the ADC | Tests on the computer, and on the ESP32 with nothing wired to it | A real I2C device, and known voltages to compare with |
| [Drivers](sdk/devices.md) for buttons, lights, a distance and a voltage | Tests with simulated parts, and on the ESP32 with nothing connected | Any real part |
| The [test bench](../../../../docs/bench.md) with seven devices | The program starts, and names each part as missing | The bench itself |
| The [`auris` command](cli/index.md) | All commands on these pages | A normal release |

## In the packages and power phase

| What | State |
|---|---|
| [Package metadata](../../../../docs/packages.md) | Done |
| [Drivers in C](drivers/c-drivers.md), and one native and one C driver as packages | Done. Tried on the ESP32 with simulated sensors |
| [UART](drivers/serial-lines.md), [SPI](sdk/devices.md#a-device-on-spi), [PWM](sdk/devices.md#pwm), [pulse inputs](sdk/devices.md#pulses) and [1-Wire](sdk/devices.md#a-temperature), also all at once beside I2C | Done on the ESP32 with nothing connected. No real device was tried |
| [Device shell](sdk/shell.md) | Works on the ESP32 in Micro, also in a release. Missing: Lite and Nano on a board, and pins, settings and files |
| [Sleep, schedules](sdk/sleep-schedules.md) and [the time of day](sdk/clock.md) | Partly. They work on the ESP32. The current was not measured |
| [Marketplaces](cli/marketplace.md), [`auris add`](cli/add.md) and [`auris publish`](cli/publish.md) | Partly. Tried on one Mac. No package is published yet |
| [Power service](sdk/power.md) | Partly. It starts on the ESP32. No real battery was measured |
| [Versions of the tools](cli/tools.md) | Partly. Tried on one Mac with copies of one compiler |
| [Kinds of devices](drivers/device-classes.md) | Being built. Simulated only |
| The same image from two computers | Partly. Shown with two folders on one Mac |

[`auris test` and `auris bench`](cli/test.md) also came in. They ran [on the ESP32](../../../../benchmarks/test-and-bench-esp32.txt).

## The phases to come

These are plans, in the order in which they are to be built. Only M6 has begun. M6, M7 and AR come before the release v0.1, which is M8. The others come after it.

### M6 Connect, over Bluetooth

Your phone pairs with the device, comes back by itself, and may do only what its role allows. All messages are sealed. This phase also starts the second core for one function of a program.

- **So far:** simulated phones pair, come back with their key and exchange sealed messages, on a computer, in the emulator and, without the radio, on the ESP32. One iPhone with a [test app](../../../../docs/iphone-as-phone.md) did it over Bluetooth, and came back after [400 breaks](../../../../benchmarks/connect-iphone-37b3d6fb.txt). The radio of one [Android phone](../../../../docs/android-as-phone.md) passed the same tests, with the rest on a Mac.
- **Missing:** an app for a product, an Android phone that does all of it alone, and a review by an outside expert.
- **Shown by:** 200 disconnects, each with the state restored, and every request from a phone that is not paired refused.

### M7 Updates over Bluetooth

The [signed updates](ota/updates.md) that work over the cable today also come from a phone. After a lost connection, an update goes on where it stopped. A demo app shows how.

- **Needs:** the connection of M6.
- **Shown by:** 50 updates, 20 power cuts at each of the 11 points, and an image of 704 KiB in under 4 minutes.

### AR Application runtime

Today, an application is a part of the firmware. In this phase, it can also be installed, replaced and removed on its own, without a new firmware. Several run at once, each with its permissions. It starts with a measurement, which decides how a separate program runs on the ESP32. The [proposal](../../../../proposals/applications-and-profiles.md) has the reasons and the limits.

- **Needs:** a board with 4 MB of flash, in Micro.
- **Shown by:** a power cut at any point leaves a working device. Three applications run for 24 hours, and one that crashes does not stop the others.

### M8 Release v0.1

The first normal release, signed, with a guide for newcomers and a report that compares Auris with others.

- **Needs:** the [test bench](../../../../docs/bench.md) with its real parts.
- **Shown by:** 1,000 starts in a row, 24 hours on the test bench, and a new developer who gets to a blinking light in 15 minutes with only the guide. All earlier tests still pass.

### MP Micro Plus and Edge

Two bigger [profiles](boards/profiles.md), for chips with two cores, or with one that is fast enough and has enough memory. Threads can stay on one core or move between both.

- **First:** a plan that sets the limits for speed and memory.
- **Shown by:** Micro Plus runs on the ESP32. `auris` refuses a profile that the chip cannot have.

### AE Application ecosystem

Installed applications work together. They send each other messages, and each gets its own updates over Bluetooth. They come from a registry, also as presets for a purpose.

- **Needs:** AR, and it comes after MP.
- **Also planned:** applications on the ESP32-C6, where memory protection can keep them apart, and in Lite.

### M9 Connect, beyond Bluetooth

More ways to reach a device: Wi-Fi first, then Zigbee and Thread, LoRa and cellular. Radios work side by side, and a kit helps to add one that is outside the chip.

### M10 Updates for many devices

Updates over Wi-Fi, and later over other networks. A new version goes to a few devices first, and then to all of them. An update can change to another connection on its way, and smaller updates save time.

- **Needs:** Wi-Fi from M9.

## What does not exist yet

- **An app for phones.** The `auris` package has [Bluetooth](connect/device.md) with the feature `bluetooth`, and [pairing with the code on the label](connect/pairing.md) with the feature `connect`. The pairing was tried with simulated phones, and over Bluetooth with one iPhone and [a test app](../../../../docs/iphone-as-phone.md). No outside expert has reviewed it, so do not rely on it.
- **A number for the current in sleep.** [Deep sleep](sdk/sleep.md), [light sleep](sdk/light-sleep.md) and [sleep by itself](sdk/sleep-schedules.md) work [on the ESP32](../../../../benchmarks/sleep-esp32.txt), with nothing wired to it. Nobody has measured how much current they need, and no test ran for a night.
- **The time of day from a phone or a network.** [The clock](sdk/clock.md) takes it from the cable, which works on the ESP32, and is ready for others.
- **Updates from a phone or a network.** Signed updates work [over the USB cable](ota/cable.md).
- **Threads on the second core.** Auris uses one core of the ESP32. A program that names the kernel port itself can run [one function on the other core](kernel/second-core.md), and that was tried in the emulator and on one board. The supervisor does not watch it yet.
- **A normal release.** Previews are on the [releases page](https://github.com/knoxpo/auris-micro-os/releases). If it is empty, [build the command yourself](contributing/setup.md).

## Computers

macOS on Apple silicon is the only system where everything was tried. On Linux and on Windows x64, `auris setup`, `new`, `build` and `doctor` work on GitHub's computers. Nobody has used a board there yet. On Windows, `flash`, `monitor` and the questions have not been tried at all.
