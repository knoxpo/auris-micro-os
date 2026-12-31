# Drivers in C

A package can bring a driver in C: its C source, a build script and a Rust adapter. A program uses only
the adapter, so it needs no unsafe code. The example is [auris-sht3x](../examples/packages/sht3x), for a
temperature and humidity sensor.

**C code shares the memory of the firmware and can corrupt it.** Rust cannot check what C code does with
a pointer. One wrong write can damage any thread, the kernel or data on its way to flash, and the fault
often shows up somewhere else. Use C for code that exists already and is tested. Write new drivers in
Rust.

## The package

```text
Cargo.toml        links, metadata with c_code = true
build.rs          one call of auris_c::compile
README.md         with the warning above
src/lib.rs        the Rust adapter
src/sht3x.c       the C source, and its headers
```

```toml
[package]
name = "auris-sht3x"
links = "auris_sht3x"           # C has one space for all names, so only one version fits a program

[package.metadata.auris]
c_code = true                   # and the rest, as docs/packages.md says

[build-dependencies]
auris-c = { path = "../auris-micro-os/tools/c" }    # the same Auris as the project
```

A project from a released `auris` has no such folder. There, take the same address and tag as in the
`auris` line of the project. `auris-c` comes with the first version after `0.1.0-preview.1`, and nobody
has tried this form yet:

```toml
auris-c = { git = "https://github.com/knoxpo/auris-micro-os", tag = "v<version>" }
```

```rust
fn main() {
    auris_c::compile(&["src/sht3x.c"], &[]);
}
```

The second list is for options such as `-DNAME=1` and `-Isrc/vendor`. The C files and headers have to be
inside `src`: a change there compiles them again, and the build report finds them there. A header from
anywhere else ends the build, except those of the compiler.

## The border

- Only fixed-width numbers, opaque handles, sizes and status codes cross it. No Rust reference, no
  `bool`, no enum and no structure whose size the other side does not check.
- Helpers are `static`, and every other name in C starts with the name of the package. C has one space for
  all names. If two packages in a program have the same one, the linker says `multiple definition`.
- The adapter gives the C code its bus and its delay, as functions with a handle. So the C code knows no
  chip and no pin, and a test can simulate the part. A driver that needs FreeRTOS has to be changed first,
  or it does not fit.
- Both sides check each pointer and each length that they get. The adapter never makes a Rust slice from
  a length that it has not limited.
- A status that the adapter does not know is an error too, and never a reading.
- Nothing unwinds through C. A panic inside a function that C has called ends the program.
- No heap, and no variable that stays between two calls. Then several threads can use the driver at once,
  each with its own part. If the source has such a variable, only one thread may use it.
- The adapter says who may call it. One that waits for a bus belongs in a thread, never in an interrupt
  handler.

## How it is compiled

For the ESP32, with the `xtensa-esp32-elf-gcc` that `auris setup` installs and that Auris also links with.
For tests on your computer, with its own `cc`. No other target works yet.

| Option | Why |
|---|---|
| `-mabi=windowed`, `-mlongcalls` | Calls work as in Rust, and also reach from RAM to flash |
| `-ffreestanding`, `-nostdinc` | There is no C library. Only headers such as `stdint.h` and `stddef.h`, which belong to the compiler |
| `-ffile-prefix-map` | No path of your computer gets into the program |
| `-Werror=date-time` | `__DATE__` and `__TIME__` are refused, because they give another program each time |
| `-ffunction-sections`, `-Os` | The linker drops what nobody calls |

A function such as `printf`, `malloc` or `rand` ends the build, when it includes the header or in the
linker. Rely only on `memcpy`, `memmove`, `memset` and `memcmp`, which are in the ROM of the chip. A few
more, such as `strlen`, can be there by chance.

Some C that calls no function fails too, with a name such as `__popcountsi2` from the linker. There GCC
wants a helper from its own library, which Auris does not link. `__builtin_popcount` is one. Counting
zeros, swapping bytes, 64-bit division, and `float` and `double` work.

Two things that existing code may use are refused by the linker, because Auris does not prepare them:
variables with `_Thread_local`, and functions with `__attribute__((constructor))`, which would run before
`main`.

GCC uses registers of the chip that Rust does not, for loops for example. The kernel saves them when
threads switch, and `c-driver-test` checks that.

The variable `CFLAGS` changes nothing. The same source gives the same image, as
[every program](same-image.md).

## What `auris build` does

- It refuses the build before it compiles anything if a package has `c_code = true` and the C compiler is
  missing.
- It refuses a package with [Auris metadata](packages.md) whose build script links C code or a finished
  library, if `c_code = true` is missing. The message names the file and the line.
- The [report](build-report.md) lists every package with C code or a finished library, also those without
  metadata, and repeats the warning. The code counts for its package.

Plain `cargo build` checks none of this.

## Test it

```bash
cargo test -p auris-sht3x                                    # on this computer, with a simulated sensor
scripts/emulator.sh c-driver-test 60 "c driver tests done"   # in the emulator
scripts/run.sh c-driver-test 20 "c driver tests done"        # on the ESP32, with nothing connected
```

`c-driver-test` also has the simulated sensor. It shows that Rust and C work together on the chip, and not
that the sensor works.

## Not done yet

- A run on the ESP32, and a real sensor.
- C++. The plan allows it only behind a wrapper in C, and `auris_c` refuses it.
- Windows: tests on the computer need a program named `cc` there. Nobody has tried it.
- Finding C code that a package brings in another way than through Cargo's `rustc-link-lib`, such as
  a plain linker argument.
