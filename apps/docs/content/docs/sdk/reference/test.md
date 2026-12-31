---
description: The calls of a test and of a measurement of a project.
branch: phase/5-packages-and-power
code: [crates/auris/src/test.rs, crates/auris/src/bench.rs]
---

# Test reference

These are in the modules `auris::test` and `auris::bench`, for a program for the ESP32. [auris test and auris bench](../../cli/test.md) shows how to use them.

## Tests

::api crates/auris/src/test.rs check as test::check

::api crates/auris/src/test.rs skip as test::skip

::api crates/auris/src/test.rs done as test::done

## Measurements

::api crates/auris/src/bench.rs run as bench::run

::api crates/auris/src/bench.rs done as bench::done
