# Test reference

These are in the modules `auris::test` and `auris::bench`, for a program for the ESP32. [auris test and auris bench](/docs/cli/test.md) shows how to use them.

## Tests

## `test::check`

```rust
pub fn check(good: bool, name: &str)
```

One check, which passes if `good` is true.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/test.rs#L25)

## `test::skip`

```rust
pub fn skip(name: &str, why: &str)
```

A check that cannot run here. It does not fail the test.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/test.rs#L36)

## `test::done`

```rust
pub fn done() -> !
```

Ends the test: switches the outputs off, prints the counts and waits. Call it from a thread, and
once. Another thread that goes on can set an output again.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/test.rs#L43)

## Measurements

## `bench::run`

```rust
pub fn run(name: &str, samples: u16, mut sample: impl FnMut())
```

Calls `sample` this many times, and prints one line with the median, the time that 99% stay below,
and the longest.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/bench.rs#L29)

## `bench::done`

```rust
pub fn done() -> !
```

Ends the measurement: switches the outputs off, says so and waits. Call it from a thread, and once.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/auris/src/bench.rs#L46)
