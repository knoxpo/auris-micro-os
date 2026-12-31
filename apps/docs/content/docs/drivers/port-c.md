---
description: Bring an existing driver in C into Auris, with its source, a build script and an adapter in Rust.
branch: main
code:
  - examples/packages/sht3x/Cargo.toml
  - examples/packages/sht3x/build.rs
  - examples/packages/sht3x/src/lib.rs
  - examples/packages/sht3x/src/sht3x.c
  - examples/packages/sht3x/src/sht3x.h
  - tools/c/src/lib.rs
  - docs/c-drivers.md
  - tools/cli/src/driver.rs
---

# Port a C driver

You keep the C source and write a small adapter in Rust around it. Programs see only the adapter and need no unsafe code. The example is [`auris-sht3x`](../../../../../examples/packages/sht3x), for a temperature and humidity sensor.

**C code shares the memory of the firmware and can corrupt it.** For a small part, [a new driver in Rust](create.md) is often less work. Port C that exists, is tested, and is too large to write again.

## 1. Does the source fit?

| The source uses | What to do |
|---|---|
| Functions that you give it for the bus and the delay | It fits. Many makers write their drivers so |
| `Wire`, `HAL_I2C_...`, `i2c_master_...` or another library of one chip | Replace these calls by the functions of step 3 |
| FreeRTOS, such as `vTaskDelay` or a mutex | Take it out. Use the delay of step 3 |
| `printf`, `malloc`, `rand` | Take it out. The build ends otherwise |
| `memcpy`, `memmove`, `memset`, `memcmp` | Fine |
| `float`, `double` | Works |
| Variables that stay between two calls | Move them into a struct that the caller has. Otherwise only one thread may use the driver |
| C++ | Is not built |

Also look at the licence, and keep its text in the package.

## 2. The package

One command writes it, with the border and the adapter of the next steps, and tests that pass:

```bash
auris driver new acme-sht3x --kind c
cd acme-sht3x
auris driver test
```

```text
Cargo.toml        what it needs, and that it has C
build.rs          names the C files to compile
README.md         with the warning above
src/lib.rs        the adapter
src/driver.c      put your C source here, or call it from here
src/driver.h      the border
src/tests.rs      a pretended part, and the tests
```

Copy your C files into `src`, and name them in `build.rs`. Each place that you have to change says `CHANGE`. The rest of this page explains the parts, with the names of the example. This is what `Cargo.toml` says:

```toml
[package]
name = "acme-sht3x"
version = "0.1.0"
edition = "2024"
links = "acme_sht3x"            # only one version of the C code fits a program

[package.metadata.auris]
schema = 1
kind = "driver"
adi = 1
chips = ["esp32"]
c_code = true                   # auris build refuses C without it
stack_bytes = 176
buffer_bytes = 6
heap = false

[package.metadata.auris.bind.bus]
type = "i2c"

[dependencies]
embedded-hal = "1.0.0"

[build-dependencies]
auris-c = { path = "../auris-micro-os/tools/c" }   # your path is there already
```

`build.rs` is one call. All C files and headers have to be inside `src`:

```rust
fn main() {
    auris_c::compile(&["src/sht3x.c"], &[]);
}
```

The second list takes options such as `-DNAME=1` and `-Isrc/vendor`.

## 3. The border in C

The C code knows no bus. It gets functions, and a handle that it gives back to them:

```c
struct sht3x_port {
    void *handle;
    /* Both move exactly `length` bytes, and return 0 if that worked. */
    int32_t (*write)(void *handle, uint8_t address, const uint8_t *bytes, uint32_t length);
    int32_t (*read)(void *handle, uint8_t address, uint8_t *bytes, uint32_t length);
    /* At least so long. */
    void (*wait_ms)(void *handle, uint32_t ms);
};
```

One function does the work and returns a status:

```c
int32_t sht3x_measure(const struct sht3x_port *port, uint32_t port_size, uint8_t address,
                      struct sht3x_reading *reading, uint32_t reading_size);
```

- Only numbers with a fixed width, pointers and sizes cross the border. No `bool` and no enum.
- Both sizes are checked, so a struct that differs on the two sides is an error and not damage.
- Helpers are `static`. All other names start with the name of the package, because C has one space for all names.

If the code of the maker has another interface, leave its files as they are. Write one more C file with these functions that calls it.

## 4. The adapter in Rust

It repeats the types of the header, with `#[repr(C)]`:

```rust
    #[repr(C)]
    pub struct Port {
        pub handle: *mut c_void,
        pub write: Option<unsafe extern "C" fn(*mut c_void, u8, *const u8, u32) -> i32>,
        pub read: Option<unsafe extern "C" fn(*mut c_void, u8, *mut u8, u32) -> i32>,
        pub wait_ms: Option<unsafe extern "C" fn(*mut c_void, u32)>,
    }
```

Behind the handle are the bus and the delay of the caller. Each function checks what C gives it before it makes a slice of it:

```rust
    unsafe extern "C" fn write(
        handle: *mut c_void,
        address: u8,
        bytes: *const u8,
        length: u32,
    ) -> i32 {
        // SAFETY: the C code gives back the handle of `port`, during the call that got it.
        let Some(caller) = (unsafe { handle.cast::<Self>().as_mut() }) else {
            return c::BUS;
        };
        if !caller.allows(address, bytes, length) {
            return c::BUS;
        }
        // SAFETY: not null, and the C code has so many bytes there. `allows` has limited them.
        let bytes = unsafe { core::slice::from_raw_parts(bytes, length as usize) };
        let result = caller.bus.write(address, bytes);
        caller.keep(result)
    }
```

```rust
    fn allows(&mut self, address: u8, bytes: *const u8, length: u32) -> bool {
        let good = address == self.address && !bytes.is_null() && (1..=LONGEST).contains(&length);
        self.broken |= !good;
        good
    }
```

The rest is a safe type with a safe method:

```rust
pub struct Sht3x<B> {
    bus: B,
    address: u8,
}
```

Every status becomes a value or an error. **One that you do not know is an error too.** [The whole adapter](../../../../../examples/packages/sht3x/src/lib.rs) has about 200 lines. The one of the template is almost the same.

## 5. Test it on your computer

`auris-c` also compiles the C code for your computer, with its `cc`. So a pretended sensor works as for a driver in Rust:

```bash
auris driver test
```

Test these too, because the compiler does not check them for C:

- the sizes and the places of the fields are the same on both sides
- each transfer that can fail, one after the other
- an answer with wrong bits

## 6. Use it

The C compiler for the chip comes with `auris setup`. The build script runs on your computer, so `auris add` asks for it:

```bash
auris add acme-sht3x --path ../acme-sht3x
auris build
```

A board file cannot name a driver of version 1. It names the place, and the program makes the driver:

```toml
[devices.climate]
driver = "auris-i2c-device"
bind = { bus = "i2c0" }
address = 0x45
```

```rust
let mut clock = ThreadClock::new(&cx);
let mut climate = Sht3x::new(board.climate.bus.in_thread(&cx), board.climate.address);
```

If the part is a light or a light sensor, the adapter can get [the same layer as a ported Rust crate](port-rust.md#put-it-in-a-package-for-auris), with `adi = 2`. Nobody has tried that with C yet.

## If the build fails

| Message | Reason |
|---|---|
| `multiple definition` | Two packages have the same name in C. Make it `static`, or give it your prefix |
| A header is not found | There is no C library. Only headers of the compiler, such as `stdint.h`, and those in `src` |
| `undefined reference to __popcountsi2` or similar | GCC wants its own library, which Auris does not link. Write that part another way |
| The package has C code, but not `c_code = true` | Add it, and the warning to the README |

[Drivers in C](c-drivers.md) says what was tested, and [the rules for the border](../../../../../docs/c-drivers.md) has every option of the compiler.
