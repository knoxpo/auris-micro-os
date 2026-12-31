# Proposal: `auris test` and `auris bench`

Status: agreed on 31 December 2026, with all seven recommendations of
[Decisions for the owner](#decisions-for-the-owner), and built the same day. It ran on the
ESP32 from a Mac ([output](../benchmarks/test-and-bench-esp32.txt)), and the tests of
`examples/tested` in the emulator. [auris test and auris bench](../apps/docs/content/docs/cli/test.md) describes it.

## Recommendation

A test of a project is a whole program in `tests/`, and a measurement is one in `benches/`.
`auris` builds each, puts it on the board or in the emulator, and reads what it prints, in the
words that the tests of this repository already use. There is no test framework and no new
protocol.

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

and in `Cargo.toml`, as Cargo wants it for a test without its own test runner:

```toml
[[test]]
name = "queue"
harness = false
```

```text
$ auris test
queue: on the board at /dev/cu.usbserial-0001
pass adds
skip sensor: no sensor on this board
test done: 1 passed, 0 failed, 1 skipped
queue: ok
```

**Which test runs** is the file that was built. One program holds one test file, so the board
needs no command from the computer. `auris test queue` runs one, `auris test` all, one after
another in the order of their names.

**How it ended.** `check` prints `pass <name>` or `FAIL <name>`, and `skip` prints
`skip <name>: <why>`. `done` switches the outputs off, prints the counts and waits. A test
fails if:

- a check failed, or a line says `FAIL`;
- the lines do not add up to the counts, because one was lost on the way;
- the program panicked, or restarted without saying so (what `scripts/test_log.py` looks for);
- the last line did not come within the limit, 60 seconds, or `--seconds`;
- there were no checks at all.

The exit code is 0 only if every test ran and passed. 3 stays for a problem with the board.
`--json` gives the counts and the names. Skips are shown, and do not fail.

Tests that crash on purpose, such as `panic-test`, stay scripts: the computer would have to
know what each one expects.

**Emulator.** `auris test --emulator` runs the same image in Espressif's emulator, as
`scripts/emulator.sh` does. It needs no board and takes no lock. Its last line always says
`emulator, not hardware`.

## A measurement

`benches/clock.rs` is built the same way, with `[[bench]]` and `harness = false`.

```rust
bench::run("reading the clock", 10_000, || {
    core::hint::black_box(cx.now());
});
bench::done()
```

```text
$ auris bench clock
result reading the clock: median 600 ns, 99% 700 ns, longest 4000 ns
stored in benchmarks/clock-esp32-1a2b3c4d5e6f.txt
```

The numbers above are made up. `run` is the histogram of `examples/esp32/benchmark`, about
2 KB of RAM, with one change. That one counts 1,000 steps of 0.1 us and puts all longer samples
in the last step, so anything over 100 us would have a wrong median and 99%. `bench::run` must
grow its range instead: a sample that does not fit joins the steps in pairs and doubles their
width. A step then stays below 1/500 of the longest sample, or 0.1 us. One very long sample
makes all steps wider. A measurement of a thread switch needs a second thread of the same
priority that gives way too, or `give_way` returns without a switch. A program may also print
`result` lines of its own. The file holds what
`scripts/benchmark.sh` stores: the Git ID of the project (`-dirty` if changed, `unknown` without
Git), the compiler, the release profile, the board file, and the program's size in flash and
RAM from the build report. A run that panics, restarts or does not end stores nothing.

There are no limits, targets or comparison with an earlier run. A script can read the files.

## The board

Both commands write over the program on the board, and leave the last test there. `auris flash`
puts the program back. The stored data of the project stays on the board, and a test that
writes to storage writes to that same data. A test drives the real pins of the board file.

The board must be held from the write to the last line, and `auris` has no lock: it only fails
if another program has the port open right now. It would lock a file for each port in
`~/.auris/locks/` with the standard library, so no new crate. `test`, `bench` and `flash` take
it. If it is held, they say by whom and wait. Unlike `scripts/board.py` there is no order among
those who wait. The scripts of this repository keep their own queue, and also take this lock, so
that the two see each other.

## Costs

- **Board time and flash wear.** Each file is one build of the program, one write and one
  restart. Ten tests write the flash ten times. Nothing has been timed.
- **In a project.** The lines in `Cargo.toml` for each file, and no code in the normal program.
  `build.rs` must pass the linker settings to tests and benches too, so projects that exist
  need that change. `auris test` would say which line is missing.
- **Code.** In the system, a small module for `test` and `bench`. In `auris`, building a named
  test or bench (today `build` takes exactly one program), reading the lines with the code of
  `monitor`, the lock, and starting the emulator, rewritten from `scripts/qemu.py`.
  `auris setup` must also offer the emulator, which only `scripts/setup.sh` fetches now.
- **Checked first.** Cargo builds such a `[[test]]` and `[[bench]]` for the chip, and
  `cargo check --all-targets`, which editors run, checks the tests and passes without a false
  error. Both needed `build.rs` to pass `cargo:rustc-link-arg=`: with `-bins` the link fails.

## Order of work

1. `auris test` on the board, with `test::check`, `skip`, `done` and the lock.
2. `--emulator`, and the emulator in `setup`.
3. `auris bench`.

## Decisions for the owner

Agreed on 31 December 2026, all as recommended.

| | Question | Agreed |
|---|---|---|
| 1 | One program per test file, or many tests in one program that the computer picks from? | One per file. Simple, and a crash stops only its own file. More writes |
| 2 | Cargo's `tests/` and `benches/`, or folders of Auris's own? | Cargo's. People know them. Step 1 has to show that they work |
| 3 | Where does `auris test` run without an option? | On the board. The emulator only when asked for, so that its pass is never taken for one of the hardware |
| 4 | May a test write over the program and use the project's stored data? | Yes, and say so before the first write. Erasing or restoring data is not part of this |
| 5 | Emulator for `bench`? | No. Its time is counted in instructions, not measured |
| 6 | Does `flash` take the board lock too? | Yes, or it can cut a test of another terminal in half |
| 7 | Store results in the project? | Yes, in `benchmarks/`, as this repository does. Committing them is the person's choice |
