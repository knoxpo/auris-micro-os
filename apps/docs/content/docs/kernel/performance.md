---
description: Measured times and memory of the kernel on the ESP32, with the targets and the settings.
branch: main
code: [benchmarks/esp32-5b446970b735.txt, scripts/benchmark.sh, examples/esp32/benchmark/src/main.rs]
---

# Measured speed and memory

These numbers come from a real ESP32 at 240 MHz, with one core. The [stored result](../../../../../benchmarks/esp32-5b446970b735.txt) names the commit, the compiler and all settings.

## Speed

| What | Median | 99 of 100 | Longest | Target |
|---|---|---|---|---|
| Thread switch | 4.0 µs | 4.0 µs | 6.2 µs | 5 µs, met |
| Interrupt to waiting thread, idle system | 5.2 µs | 5.2 µs | 13.0 µs | 20 µs, met |
| Semaphore release to a more urgent thread | 4.3 µs | 4.3 µs | 12.0 µs | |
| Mutex, lock and unlock, free | 3.6 µs | 3.6 µs | 50.7 µs | |
| Reading the clock | 0.4 µs | 0.4 µs | 12.0 µs | |

The thread switch is one where a thread gives way to another of the same priority. A switch after an interrupt saves more registers.

The targets apply to 99 of 100 samples. The longest thread switch is the very first one, whose code still came from flash. All others stayed below 5 µs. The stretch target of 2 µs for a switch is not reached.

## Memory

| What | Bytes |
|---|---|
| Kernel, without stacks | 3,396. The target of 4 KiB is met |
| Start-up code, without stacks | 140 |

## Measure it yourself

With a board connected:

```bash
scripts/benchmark.sh
```

This runs the `benchmark` example and stores the result in `benchmarks/`, with the build ID and the settings. It overwrites the first 1 MiB of the flash.
