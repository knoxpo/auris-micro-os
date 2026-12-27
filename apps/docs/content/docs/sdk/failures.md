---
description: What the system does after a panic, an exception, a stack overflow or a hang.
branch: phase/4-ota-core
code:
  - ports/esp32/start/src/lib.rs
  - ports/esp32/kernel/src/crash.rs
  - ports/esp32/runtime/src/fault.rs
  - ports/esp32/chip/src/wiring.rs
  - examples/esp32/crash-test/src/main.rs
---

# When a program fails

A program that fails does not stay broken: the device resets, keeps a record, and starts again.

| What happens | How it is noticed | What follows |
|---|---|---|
| A panic | At once | Message, record, reset |
| A processor exception, such as reading an address that is not allowed | At once | Registers on the serial port, then as for a panic |
| A thread overruns its stack | At the next [switch](../kernel/threads.md#stacks) | As for a panic |
| The main stack or the interrupt stack overflows | At once, by a watchpoint of the processor | As for a panic |
| A thread does not check in in time | By the [supervisor](supervisor.md), if the program has one | Message, record, reset |
| The whole system hangs during the first five seconds, or at any time with a supervisor | By the [watchdog](../boards/espressif/esp32-devkit-v1/watchdog.md) | Reset, and a record at the next start |

After a panic or an exception, the system switches all [lights and indicators](devices.md#lights) off before it does anything else. When a program hangs, they stay as they are.

The [crash record](../kernel/crash-records.md) says which thread was running. The next start prints it.

## After an update

For the first five seconds, a new version is [on trial](../ota/trial.md). If it fails in that time, the reset brings back the last version that worked. This was tested on the ESP32 with a panic, and with a hang while all interrupts were masked.

A program written with [`auris flash`](../cli/flash.md) has no trial. If it fails, it simply starts again.

After the five seconds, the version has confirmed itself. With a [supervisor](supervisor.md), it does that only once its self-test passes, within 60 seconds. If it fails later, the same version starts again.

## What is not noticed without a supervisor

- **Threads that loop or wait forever,** even if all of them do. The thread that confirms the version is the most urgent one, so it still runs. The watchdog helps only when the whole system stops, for example with interrupts masked.
- **A hang after the trial.** The start-up watchdog stops once the trial is over. A program with the `auris` package has no watchdog after that.
- **A function that jumps over the guard** at the end of a stack, for example with a large array.
