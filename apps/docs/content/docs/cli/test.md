---
description: Run the tests and measurements of a project on the board, or the tests in the emulator.
branch: phase/5-packages-and-power
code: [tools/cli/src/testing.rs, tools/cli/src/lock.rs, tools/cli/src/emulator.rs, crates/auris/src/test.rs, crates/auris/src/bench.rs]
---

# auris test and auris bench

```bash
auris test
auris test --emulator
auris bench
```

A test of a project is a whole program in `tests/`, and a measurement is one in `benches/`. `auris` builds each, puts it on the board, restarts it and reads what it prints. With a name, such as `auris test queue`, only that file runs. Without one, all run in the order of their names.

**Both write over the program on the board**, and leave the last one there. `auris flash` puts your program back. What the project has stored stays on the board, and a test that writes to storage writes to that same data. A test drives the real pins of the board file.

On the ESP32, from a Mac, the test and the measurement of `examples/tested` passed, and a failed check and a panic were reported ([output](../../../../../benchmarks/test-and-bench-esp32.txt)). Nobody has tried them on Linux or Windows.

## A test

`tests/queue.rs`:

```rust
#![no_std]
#![no_main]

use auris::{ThreadCx, test};

#[auris::main(priority = 5, stack = 4096)]
fn main(cx: ThreadCx) -> ! {
    test::check(1 + 1 == 2, "adds");
    test::skip("sensor", "no sensor on this board");
    test::done()
}
```

and in `Cargo.toml`, as Cargo wants it for a test that brings its own start:

```toml
[[test]]
name = "queue"
harness = false
```

```text
queue: on the board at /dev/cu.usbserial-0001
pass adds
skip sensor: no sensor on this board
test done: 1 passed, 0 failed, 1 skipped
queue: ok
1 passed, 0 failed, 1 skipped
```

A test fails if:

- a check failed, or a line starts with `FAIL`;
- the lines do not add up to the counts, because one was lost or a line of your own starts like them;
- the program panicked, or restarted without saying so, also just after the last line;
- the last line did not come within 60 seconds, or what `--seconds` says;
- there were no checks at all.

To restart on purpose, a program says so first: it prints the line `     restarting`, exactly, with five spaces before the word. The checks are then counted from the new start.

Skips are shown, and do not fail. Exit code 0 means that every test ran and passed. 3 is a problem with the board. `--json` gives the counts and the names.

The example [`examples/tested`](https://github.com/knoxpo/auris-micro-os/tree/main/examples/tested) has a test and a measurement. A project made by an older `auris` needs one change in `build.rs`: `cargo:rustc-link-arg=` in place of `cargo:rustc-link-arg-bins=`. `auris test` says so.

## In the emulator

`auris test --emulator` runs the same image in Espressif's emulator. It needs no board. `auris setup emulator` installs it, on a Mac with Apple silicon only. The last line says `emulator, not hardware`: a pass there says nothing about the radio, the ADC, pins or timing.

## A measurement

`benches/clock.rs`, with `[[bench]]` and `harness = false`:

```rust
#[auris::main(priority = 5, stack = 8192)]
fn main(cx: ThreadCx) -> ! {
    bench::run("reading the clock", 10_000, || {
        core::hint::black_box(cx.now());
    });
    bench::done()
}
```

`bench::run` prints a line `result reading the clock: median ... ns, 99% ... ns, longest ... ns`. A program may print `result` lines of its own. A measurement of a thread switch needs a second thread of the same priority that gives way too, or `give_way` returns without a switch.

The results go into `benchmarks/<name>-esp32-<Git ID>.txt` in the project, with the compiler, the release profile, the board file and the size of the program. The ID ends with `-dirty` if the repository has changes or new files that are not committed, outside `benchmarks/`, and is `unknown` without Git. A run that panics, restarts or does not end stores nothing. There are no limits and no comparison with an earlier run. There is no `--emulator`, because the emulator counts instructions and measures no time.

## One at a time

`test`, `bench` and `flash` lock the port in `~/.auris/locks/`. Whoever comes second says who has the board, and waits. Those who wait have no order.

## Options

| Option | Meaning |
|---|---|
| `--port <PORT>` | The serial port of the board |
| `--emulator` | Only `test`: run without a board |
| `--seconds <N>` | How long to wait for the last line of each file. Without it, 60 |
| `--locked` | Stop if `Cargo.lock` would change |
| `--json` | Prints the result as JSON |

See the [calls of `test` and `bench`](../sdk/reference/test.md).
