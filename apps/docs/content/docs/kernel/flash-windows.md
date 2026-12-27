---
description: Why the system stands still while flash is written, and how the kernel makes that visible.
branch: main
code: [crates/kernel/src/window.rs, ports/esp32/kernel/src/flash.rs]
---

# Flash windows

Most code runs straight from flash. While flash is written or erased, the processor cannot read it. So all threads, and every handler whose code is in flash, have to stand still for that time.

A **flash window** is one such operation, for one page or one sector. Reading through flash commands needs one too. The kernel closes everything that needs flash, runs the operation, and measures how long it took.

```steps One flash window
# The listener hears Opens | For example, to switch a motor to a safe state
# Switches and handlers in flash are held back | The clock goes on
# * One page or one sector is written | Handlers in RAM still run
# Everything goes on | Whatever waited comes at once
# The listener hears Closed | With the time that it took
```

## What still runs

On the ESP32, the kernel's code is in RAM. A handler that is in RAM too, with everything that it calls, runs during a window. The handler for [serial input](../boards/espressif/esp32-devkit-v1/serial-and-pins.md#input) is one, so input is not lost while flash is written. The interrupts of the [radio](../connect/radio-copy.md#what-it-takes) wait.

## Listen to windows

`on_flash_window` sets one function that hears about every window, in the thread that opens it:

```rust
use auris_kernel::{FlashWindow, longest_flash_window, on_flash_window};

fn listener(window: FlashWindow) {
    match window {
        FlashWindow::Opens => { /* threads are about to stop */ }
        FlashWindow::Closed(time) => { /* they stood still for this long */ }
    }
}

on_flash_window(&cx, Some(listener));
let longest = longest_flash_window(&cx);
```

These calls are in `auris-kernel`. The `auris` package does not pass them on, and does not give programs access to flash yet.

## Write from a thread

In the ESP32 port, `WindowedFlash` splits work into one window for each page of 256 bytes or sector of 4 KiB. Other threads and interrupts run in between. The start package uses it to [confirm a new version](../ota/trial.md).
