---
description: A package can bring a driver in C, with a Rust adapter that the program uses.
branch: main
code: [tools/c/src/lib.rs, examples/packages/sht3x/src/lib.rs, examples/packages/sht3x/src/sht3x.c, docs/c-drivers.md]
---

# Drivers in C

A package can hold C source, a build script and a Rust adapter. A program uses only the adapter, so it needs no unsafe code.

**C code shares the memory of the firmware and can corrupt it.** Rust cannot check what C code does with a pointer. Use C for code that exists and is tested, and write new drivers in Rust.

The package says `c_code = true` under `[package.metadata.auris]`, and its `build.rs` calls `auris_c::compile`. `auris build` refuses C code without that mark, and the [build report](../cli/build-report.md) lists the package.

The example is [`auris-sht3x`](../../../../../examples/packages/sht3x/src/lib.rs), for a temperature and humidity sensor. It passes on the ESP32 with a [simulated sensor](../../../../../benchmarks/phase-5-esp32.txt). No real sensor was tried. C++ is not built.

[The rules for the border and the compiler options](../../../../../docs/c-drivers.md) are in the repository.
