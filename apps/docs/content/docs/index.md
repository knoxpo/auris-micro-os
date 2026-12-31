---
description: Why Auris Micro OS exists, what it has today, and how its layers fit together.
branch: main
code: [README.md, crates/kernel/src/lib.rs, crates/auris/src/lib.rs, crates/kernel/src/port.rs, crates/boot/src/lib.rs, docs/roadmap.md]
---

# Overview

Auris Micro OS is a small real-time operating system in Rust, for devices with little memory. It has its own kernel and its own bootloader. The first supported chip is the ESP32, revision 3.0 or newer.

## What the name means

Auris stands for **A**daptive **U**nified **R**untime for **I**ntegrated **S**ystems.

| Word | What it says about the system |
|---|---|
| Adaptive | An image holds only what the program asks for, and the kernel is not tied to one chip |
| Unified | The kernel, the bootloader, the package for programs and the command are made to work together |
| Runtime | It runs below your program: it decides which thread runs, and wakes those that wait |
| Integrated Systems | It is for the small computers inside other things, such as a pump, a door bell or a sensor |

## Why it exists

Think of a small device: a pump controller, a door bell, a sensor in a field. Its own logic is often small. But the device also has to do this:

1. **React in time.** The pump must stop now, also while the device prints a log or works something out.
2. **Survive a bad update.** Nobody will open the case and connect a cable when a new version does not start.
3. **Say what went wrong.** A device that restarts at night, far away, has to tell why.
4. **Fit.** All of this has to share a few megabytes of flash, and much less memory.

None of that is the product, and every product needs it. If each team builds it again, it is tested once, on one board, by the people who are in a hurry to ship. And if it is tied to one chip, the next chip means doing it again.

**So this work belongs in one system, below the product, where it is done once and tested hard.** That is the reason for Auris.

## What follows from that

| The need | What Auris does about it | Today |
|---|---|---|
| React in time | The most urgent thread always runs. A call that could block an interrupt [does not compile](kernel/interrupts.md) | Works, and is [measured](kernel/performance.md) |
| Survive a bad update | A new version gets [one trial](ota/trial.md). If it fails, the last good one comes back | Works over serial. The transfer by radio is planned |
| Say what went wrong | A [crash record](kernel/crash-records.md) survives the reset | Works |
| Fit | One image with only what the program asks for, and a build that [refuses](cli/build.md#if-the-program-is-too-big) what is too big | Works. A project adds the [clock](sdk/clock.md), [power](sdk/power.md) and [sleep](sdk/sleep.md) services in `auris.toml`, and the [shell](sdk/shell.md) as a feature. Other services are planned |
| Move to the next chip | The kernel reaches the chip only through [one small interface](kernel/ports.md) | Works for the ESP32. The kernel also builds for RISC-V |
| Be pleasant to use | [One command](cli/index.md) creates, builds, writes and watches a project | Works on Apple silicon Macs. On Linux and Windows, [not with a board yet](status.md#computers) |

## When it is not for you yet

There is no normal release, only [previews](https://github.com/knoxpo/auris-micro-os/releases) or a local copy of [the repository](https://github.com/knoxpo/auris-micro-os). If you need Bluetooth in your own program, Wi-Fi, updates by radio or another chip today, Auris does not have it yet. An iPhone has paired with [an example](connect/first-connection.md), but the `auris` package has no Bluetooth. [Where the project stands](status.md) keeps the list, and [the comparison](https://auris.knoxpo.com/compare/) shows Auris beside Ariel OS, FreeRTOS, ESP-IDF, Zephyr and others.

## What it has today

- **[A kernel](kernel/index.md)** with preemptive [threads](kernel/threads.md) of fixed priority. It never allocates memory and has no periodic tick.
- **[Primitives](kernel/primitives.md)** for threads and interrupts to work together: semaphores, mutexes with priority inheritance, queues, event flags and notifications.
- **A bootloader** with two slots. A new version gets [one trial](ota/trial.md), and the last good one comes back if it fails.
- **[Crash records](kernel/crash-records.md)** that survive a reset and say which thread failed, and why.
- **[Board files](boards/board-files.md)** that say what is wired to which pin. The build checks them, and your program names a [device](sdk/devices.md), never a pin.
- **One package for programs**, [`auris`](sdk/package.md), and the [`auris` command](cli/index.md), which creates, builds and flashes a project.
- **[Light and deep sleep](sdk/light-sleep.md)**, [schedules](sdk/sleep-schedules.md) and [the time of day](sdk/clock.md).
- **A [shell](sdk/shell.md)** on the running device, and a [log](sdk/log.md) with short messages on the cable.
- **Serial lines, SPI, PWM, pulse inputs and 1-Wire**, tried on the ESP32 with nothing connected.
- **[Tests and measurements](cli/test.md)** of a project on the board.
- **The groundwork for [Bluetooth](connect/index.md)**: a radio driver, a host and an example that a phone can pair with. It is not in the `auris` package yet.

Only a program with the radio links a package from Espressif: the closed libraries of the Bluetooth controller, which have no public source code. A script checks that for the bootloader and for every example.

## The layers

Each layer reaches what is below it through a small interface, a bridge. That is why another chip changes neither the kernel nor your program.

Drivers for connected parts, such as buttons and sensors, lie beside the kernel. They reach the chip through the common traits of `embedded-hal`, so they work without knowing the chip. The [drivers](sdk/devices.md) pass their tests with simulated parts, and have not been tried with real ones yet.

::demo system-layers Choose a layer to see its parts, what works today, and where its bridge leads. Or choose what happens, and go through it step by step.

## Where to start

1. [Install](installation.md) the pinned tools.
2. Follow the [quick start](quick-start.md) to a program that runs on a board.
3. Read [how it works](how-it-works.md) for the way from power-on to your first thread.

[Where the project stands](status.md) lists what is finished and what is not.
