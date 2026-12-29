---
description: Interrupt levels, sources and lines of the ESP32, and what a handler may do.
branch: main
code: [ports/esp32/runtime/src/interrupt.rs, ports/esp32/chip/src/interrupt.rs]
---

# Interrupts of the ESP32

[Interrupts](../../../kernel/interrupts.md) explains how handlers and threads work together. This page is about the chip.

## Levels

A handler has level 1, 2 or 3. A higher level can interrupt a lower one. Levels 4 and 5 belong to the port, and no Rust code may handle them.

| Level | Handlers that fit |
|---|---|
| 1 | 9, of which the kernel uses one |
| 2 | 3. [Serial lines](../../../drivers/serial-lines.md) take one for each port |
| 3 | 2 |

If all places of a level are taken, `connect` panics. Handlers of the same level run in the order in which they were connected.

Three more lines of level 1 are kept for the [radio](../../../connect/radio-copy.md), because its closed library names them itself: 5, 7 and 8. `connect` never gives them out.

## Sources

| Source | Raised by |
|---|---|
| `Source::TIMER` | The alarm of the system clock. The kernel uses it |
| `Source::SECOND_TIMER` | The alarm of the second timer |
| `Source::PINS` | The edges that pins watch, for all pins together |
| `Source::SERIAL` | Serial input of the console |
| `Source::UART`, two of them | UART1 and UART2 |
| `Source::SOFTWARE`, four of them | `raise()` in a program. The runtime uses the first one |

## What a handler has to know

- It runs on a stack that all handlers share. So a thread needs room for only one saved set of registers.
- It has to clear the interrupt at its source, or it runs again and again.
- Floating point is off. Using it raises an exception.
- If its code is in flash, it waits while flash is written. See [flash windows](../../../kernel/flash-windows.md).

## Two ways to switch threads

- **A thread that calls the kernel** and has to wait switches inside that call. The compiler has already saved most registers, so this takes far less time.
- **After an interrupt**, the thread can be anywhere, so all its registers are saved.

A thread that stopped in one way can go on in the other. The kernel test mixed both in every order, with interrupts of level 1 to 3 at any moment. No register changed in 1.5 million switches.

The same test also lets two interrupted threads take turns, with a value of its own in almost every register. All came back after more than a million switches. In a0, a13, a15, lbeg and lend both threads have the same value, so only the mixed switches show that no thread gets these from another. Runs with a test from before commit `737a9ca` did not prove a million switches, because they counted interrupts and not switches. Such a run has 26 or 28 checks on the board. The corrected test has 29. [The result](../../../../../../../benchmarks/kernel-test-switches-esp32.txt)
