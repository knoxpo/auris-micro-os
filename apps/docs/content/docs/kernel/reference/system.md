---
description: What only the package auris-kernel has, for ports, storage and async tasks.
branch: main
code: [crates/kernel/src/thread.rs, crates/kernel/src/window.rs, crates/kernel/src/lib.rs, crates/kernel/src/port.rs, crates/async/src/lib.rs]
---

# Start and flash windows

The package `auris` starts the kernel and answers for the chip, so a program does not need this page. It is for those who write a port, a driver of the system or a test. All names are in the package `auris-kernel`, except `run`.

::api crates/kernel/src/thread.rs start
- start: With the package `auris`, `#[auris::main]` and `app!` lead here.

::api crates/kernel/src/thread.rs current_index

::api crates/kernel/src/thread.rs stack_check

::api crates/kernel/src/window.rs flash_window
- flash_window: [Flash windows](../flash-windows.md) explains why the system has to stand still.

::api crates/kernel/src/window.rs on_flash_window

::api crates/kernel/src/window.rs longest_flash_window

::api crates/kernel/src/window.rs FlashWindow

::api crates/kernel/src/times.rs processor_time
- processor_time: Only with the feature `times` of `auris-kernel`. With the package `auris`, [`auris inspect tasks`](../../cli/tasks.md) shows it.

::api crates/kernel/src/times.rs slept
- slept: Only with the feature `times`. It is for a port that sleeps in a thread and not in the idle thread.

::api crates/kernel/src/lib.rs NAME
- NAME: The name of the system, for the first line that it prints.

::api crates/kernel/src/lib.rs VERSION
- VERSION: The version of the kernel package.

**For a port.** [Ports](../ports.md) lists what a chip has to bring. These are the calls in the other direction, in the module `port`:

::api-inside crates/kernel/src/port.rs on_switch

::api-inside crates/kernel/src/port.rs on_alarm

::api-inside crates/kernel/src/port.rs switch_due

::api-inside crates/kernel/src/port.rs now

**For async tasks.** This one is in the package `auris-async`. Programs know it as `run_tasks`. [Async tasks](../async-tasks.md) has an example.

::api crates/async/src/lib.rs run
- run: It never returns, so call it last in the entry function of a thread.
