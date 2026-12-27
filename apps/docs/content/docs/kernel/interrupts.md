---
description: Why a blocking call in an interrupt does not compile, and how a handler wakes a thread.
branch: main
code:
  - crates/kernel/src/thread.rs
  - ports/esp32/kernel/src/lib.rs
  - ports/esp32/runtime/src/interrupt.rs
---

# Interrupts

A handler should do little: take the data, wake a thread, and return. The thread does the rest.

## Blocking does not compile

Every call that may block asks for a `ThreadCx`, which is proof of running in a thread. A handler has an `IsrCx` instead. So this is a compile error:

```rust
static READY: Semaphore = Semaphore::new(0);

fn handler(cx: &IsrCx) {
    READY.acquire(cx, Deadline::NEVER); // expected `&ThreadCx`, found `&IsrCx`
}
```

The [call made for interrupts](primitives.md#from-interrupts) compiles:

```rust
fn handler(cx: &IsrCx) {
    READY.release_from_isr(cx);
}
```

## From the interrupt to the thread

```steps A handler wakes a more urgent thread
# The interrupt comes | The processor stops the running thread and saves its registers
# The handler runs | On the interrupt stack that all handlers share
- release_from_isr: Marks the waiting thread as ready.
# * The kernel looks for the most urgent thread | If it is another one, a switch is requested
# The last handler returns | The switch happens now, to the thread that was woken
```

On the ESP32, 99 of 100 waiting threads ran [within 5.2 µs](performance.md) of the interrupt, in a system that was idle.

Interrupts of level 1 to 3 may call the kernel. The kernel masks them during its critical sections, which are short. Work that takes longer, such as waking many threads, is split into several sections, so that interrupts get in between.

## Connecting a handler

Handlers are connected in the ESP32 port and not yet through the `auris` package. The packages of the port do it like this:

```rust
use auris_chip_esp32::interrupt::Source;
use auris_kernel_esp32::in_interrupt;
use auris_runtime_esp32::interrupt::{self, Level};

fn on_pin() {
    let _edges = auris_chip_esp32::pin::take_edges();
    // SAFETY: this is a handler of level 1.
    unsafe { in_interrupt(|cx| READY.release_from_isr(cx)) };
}

interrupt::connect(Source::PINS, Level::One, on_pin);
```

- The handler has to clear the interrupt at its source, or it runs again and again. Here, `take_edges` does that.
- A handler that uses the kernel has to go through `in_interrupt`, which also does the switch.

[Interrupts of the ESP32](../boards/espressif/esp32-devkit-v1/interrupts.md) lists the sources and levels.
