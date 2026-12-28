---
description: The functions that a chip has to provide, and the calls that it makes in return.
branch: main
code: [crates/kernel/src/port.rs, ports/esp32/kernel/src/lib.rs, ports/esp32/kernel/src/crash.rs]
---

# Ports

A port connects the kernel to a chip. It defines the functions that [`crates/kernel/src/port.rs`](../../../../../crates/kernel/src/port.rs) lists, each with `#[unsafe(no_mangle)]` and the exact signature from there. The kernel has no other way to the hardware.

## What a port defines

Each name begins with `auris_port_`.

| Function | What it does |
|---|---|
| `first_frame` | Prepares the stack of a new thread, so that a switch to it calls its entry function |
| `start` | Leaves the boot stack and starts the first thread |
| `reschedule` | Asks for a switch. If interrupts are masked, it happens when they are allowed again |
| `enter`, `exit` | Mask every interrupt that may call the kernel, and restore the state from before |
| `now` | The microseconds since the reset |
| `alarm` | Calls the kernel once at a given time, or never for `u64::MAX`. It replaces the alarm before |
| `idle` | Waits for the next interrupt |
| `enter_window`, `exit_window` | Hold back switches, and every handler that may use flash, for one [flash window](flash-windows.md). The clock has to go on |
| `highest_bit` | The number of the highest bit that is set, with the fastest instructions of the chip |
| `name` | Keeps the name of a thread for a [crash record](crash-records.md). It may do nothing |

These are twelve functions. With the feature [`trace`](trace.md), there is one more: `cycles`, the fastest counter of the chip.

## What a port calls

| Function | When |
|---|---|
| `on_switch` | At a switch. It takes the stack pointer of the old thread and returns that of the new one |
| `on_alarm` | From the timer interrupt. It wakes the threads whose deadline has passed |
| `switch_due` | At the end of an interrupt, to learn whether a switch is needed |
| `stack_check` | At every switch. It names the thread if that has overrun its [stack](threads.md#stacks) |

```steps One switch between two threads
# The port saves the registers | On the stack of the thread that was running
# It calls stack_check | An overrun stack ends in a panic
# * It calls on_switch | The kernel keeps the old stack pointer and returns the new one
# The port loads the registers | From the stack of the thread that runs now
```

## The ports that exist

The [ESP32](../boards/espressif/esp32-devkit-v1/start-up.md) is the only port. It keeps the code of the kernel in RAM.

The kernel, async tasks, the Bluetooth package, the boot logic and the crash records also build for RISC-V without a change, and `scripts/check.sh` tests that they do. No RISC-V chip runs them yet.
