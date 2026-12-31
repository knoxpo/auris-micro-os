# Drivers in C

A package can hold C source, a build script and a Rust adapter. A program uses only the adapter, so it needs no unsafe code.

**C code shares the memory of the firmware and can corrupt it.** Rust cannot check what C code does with a pointer. Use C for code that exists and is tested, and write new drivers in Rust.

The package says `c_code = true` under `[package.metadata.auris]`, and its `build.rs` calls `auris_c::compile`. `auris build` refuses C code without that mark, and the [build report](/docs/cli/build-report.md) lists the package.

The example is [`auris-sht3x`](https://github.com/knoxpo/auris-micro-os/blob/main/examples/packages/sht3x/src/lib.rs), for a temperature and humidity sensor. It passes on the ESP32 with a [simulated sensor](https://github.com/knoxpo/auris-micro-os/blob/main/benchmarks/phase-5-esp32.txt). No real sensor was tried. C++ is not built.

[The rules for the border and the compiler options](https://github.com/knoxpo/auris-micro-os/blob/main/docs/c-drivers.md) are in the repository.
