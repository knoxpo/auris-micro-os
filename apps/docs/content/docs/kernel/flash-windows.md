---
description: Why the system stands still while flash is written, and how the kernel makes that visible.
branch: main
code: [crates/kernel/src/window.rs, ports/esp32/kernel/src/flash.rs, crates/boot/src/region.rs]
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

It refuses an offset or length that is not a multiple of 4, an erase that does not start at a sector, and everything outside the flash chip. Nothing is done then.

`RegionFlash` in `auris-boot` limits it to one part of flash, such as the slot that is not running. It also reads back what it writes. After each sector, and each time that a read gets past a multiple of 16 KiB, it calls a function of yours, where the thread can sleep so that less urgent ones run too:

```rust
use auris_boot::{Flash, RegionFlash};

let spare = LAYOUT.slot_region(running.other());
let mut flash = RegionFlash::new(&mut windowed, spare, LAYOUT.sector_size, || {
    cx.sleep(Duration::from_millis(20))
});
flash.erase_sector(spare.start)?;
flash.program(spare.start, &data)?;
```

`RegionFlash::for_update` is for an [update](../ota/updates.md#limited-flash): it can write the other slot, the slot choice and the progress, and only read the running slot.

`flash-test` measured how long the windows are on one ESP32: at most 23.8 ms to erase 4 KiB, and 0.6 ms to write 256 bytes. Worn or warm flash can take longer.
