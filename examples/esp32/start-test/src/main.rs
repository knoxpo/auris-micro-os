//! Tests the start-up code: static data, floating point, register windows, the flash page that
//! holds both constants and code, and then one exception per reset. Each must end in a panic with
//! the right cause and addresses, and with the output on GPIO23 switched off before anything is
//! printed. Nothing has to be connected.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

use core::{fmt::Write, hint::black_box, panic::PanicInfo};

use auris_chip_esp32::{
    LAYOUT,
    flash::{RomFlash, running_slot},
    interrupt::Source,
    pin::{Output, Pin},
    reg, reset,
    reset::Reset,
    watchdog,
};
use auris_crash::Text;
use auris_runtime_esp32::{
    interrupt::{self, Level},
    println,
};

mod asm;

auris_runtime_esp32::entry!(main);

/// Stands for a light. It is on when an exception comes.
const LIGHT: Pin = Pin::new(23).unwrap();

/// A register for software. It keeps its value until the power goes or the RTC watchdog
/// resets the chip. Holds the marker, then one bit per failed test, then the next test.
const KEPT: usize = 0x3FF4_804C;
const MARKER: u32 = 0xA5 << 24;

fn kept() -> (u32, usize) {
    // SAFETY: only this program uses the register.
    let value = unsafe { reg::read(KEPT) };
    if value & 0xFF << 24 == MARKER {
        (value >> 8 & 0xFFFF, (value & 0xFF) as usize)
    } else {
        (0, 0)
    }
}

fn keep(failed: u32, next: usize) {
    // SAFETY: as in `kept`.
    unsafe { reg::write(KEPT, MARKER | failed << 8 | next as u32) };
}

struct Crash {
    name: &'static str,
    run: unsafe extern "C" fn(),
    message: &'static str,
    /// The instruction that must be reported, where that is exact.
    at: Option<unsafe extern "C" fn()>,
}

static CRASHES: [Crash; 14] = [
    Crash {
        name: "read through a null pointer",
        run: asm::read_empty,
        message: "read from an address that is not allowed (cause 28), address 0x00000010, at ",
        at: Some(asm::read_empty_at),
    },
    Crash {
        name: "read from an address without memory",
        run: asm::read_nowhere,
        message: "read from an address that is not allowed (cause 28), address 0x80000010, at ",
        at: Some(asm::read_nowhere_at),
    },
    Crash {
        name: "write through a null pointer",
        run: asm::write_empty,
        message: "write to an address that is not allowed (cause 29), address 0x00000010, at ",
        at: Some(asm::write_empty_at),
    },
    Crash {
        name: "illegal instruction",
        run: asm::illegal,
        message: "illegal instruction (cause 0), at ",
        at: Some(asm::illegal_at),
    },
    Crash {
        name: "division by zero",
        run: asm::divide,
        message: "division by zero (cause 6), at ",
        at: Some(asm::divide_at),
    },
    Crash {
        name: "single byte from instruction RAM",
        run: asm::read_byte,
        message: "wrong kind of memory access (cause 3), address 0x40080001, at ",
        at: Some(asm::read_byte_at),
    },
    Crash {
        name: "jump into data",
        run: asm::jump_to_data,
        message: "cannot run code there (cause 2), address 0x3ffc0000, at 0x3ffc0000",
        at: None,
    },
    Crash {
        name: "level 1 interrupt without a handler",
        run: asm::interrupt_1,
        message: "interrupt of level 1 without a handler, at 0x400d",
        at: None,
    },
    Crash {
        name: "level 3 interrupt without a handler",
        run: asm::interrupt_3,
        message: "interrupt of level 3 without a handler, at 0x400d",
        at: None,
    },
    Crash {
        name: "break instruction",
        run: asm::break_here,
        message: "break instruction, at ",
        at: Some(asm::break_here_at),
    },
    Crash {
        name: "main stack overflow",
        run: fill_stack,
        message: "main stack overflow, at ",
        at: None,
    },
    Crash {
        name: "interrupt stack overflow",
        run: fill_interrupt_stack,
        message: "interrupt stack overflow, at ",
        at: None,
    },
    Crash {
        name: "flash read to a null pointer, while the cache is off",
        run: read_flash_to_nowhere,
        message: "write to an address that is not allowed (cause 29), address 0x00000010, at 0x4006",
        at: None,
    },
    Crash {
        name: "ruined stack pointer",
        run: asm::ruin_stack,
        message: "write to an address that is not allowed (cause 29), address 0x",
        at: None,
    },
];

/// Why the emulator cannot do a test, if it cannot. On a chip, nothing is skipped.
fn skip(crash: &Crash) -> Option<&'static str> {
    if !reset::emulated() {
        return None;
    }
    match crash.name {
        "single byte from instruction RAM" => Some("reads the byte"),
        "jump into data" => Some("runs data as code"),
        "main stack overflow" | "interrupt stack overflow" => Some("does not report watchpoints"),
        _ => None,
    }
}

/// The ROM function that stores the data fails, and nothing can run from flash at that point.
unsafe extern "C" fn read_flash_to_nowhere() {
    // SAFETY: nothing else uses flash. The bad address is the point.
    let _ = unsafe { RomFlash::new().read_to(0x1000, 16 as *mut u32, 64) };
}

unsafe extern "C" fn fill_stack() {
    #[allow(unconditional_recursion, reason = "the overflow is the point")]
    fn deeper(depth: u32) -> u32 {
        let here = black_box([depth; 4]);
        black_box(deeper(black_box(depth) + 1)) + here[0]
    }
    deeper(1);
}

unsafe extern "C" fn fill_interrupt_stack() {
    fn handler() {
        // SAFETY: it only fills the stack it runs on.
        unsafe { fill_stack() };
    }
    interrupt::connect(Source::SOFTWARE[1], Level::One, handler);
    Source::SOFTWARE[1].raise();
    while Source::SOFTWARE[1].is_raised() {}
}

/// Checks the message of the crash that was asked for, then does what any program can do.
#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    // First, because `on_panic` below switches it off too.
    let light = LIGHT.read();
    let mut message = Text::<160>::EMPTY;
    let _ = write!(message, "{}", info.message());
    let (failed, next) = kept();
    if let Some(crash) = next.checked_sub(1).and_then(|test| CRASHES.get(test)) {
        let mut wanted = Text::<160>::EMPTY;
        let _ = write!(wanted, "exception: {}", crash.message);
        if let Some(at) = crash.at {
            let _ = write!(wanted, "{:#010x}", at as usize);
        }
        if light {
            println!("\nthe output was still on after the report");
        } else if message.as_str().starts_with(wanted.as_str()) {
            keep(failed & !(1 << (next - 1)), next);
        } else {
            println!("\nwanted: {}", wanted.as_str());
        }
    }
    auris_runtime_esp32::on_panic(info)
}

/// RAM keeps its contents over a software reset, so leftovers of the last run would show.
fn check_statics() {
    static mut ZERO: [u32; 64] = [0; 64];
    static mut FILLED: [u32; 4] = [1, 2, 3, 4];
    // SAFETY: nothing else uses these two, and this runs once.
    unsafe {
        assert_eq!((&raw const ZERO).read_volatile(), [0; 64]);
        assert_eq!((&raw const FILLED).read_volatile(), [1, 2, 3, 4]);
        (&raw mut ZERO).write_volatile([!0; 64]);
        (&raw mut FILLED).write_volatile([!0; 4]);
    }
}

/// 20 nested calls need far more than the 64 registers there are, so every size of overflow
/// and underflow happens.
fn check_windows() {
    let sum = 20 * 21 / 2;
    // SAFETY: these functions only use registers and their own stack.
    unsafe {
        assert_eq!(asm::calls_of_4(20), sum);
        assert_eq!(asm::calls_of_8(20), 2 * sum);
        assert_eq!(asm::calls_of_12(20), 3 * sum);
        assert_eq!(asm::moves_stack_4(5), 5 + 7);
        assert_eq!(asm::moves_stack_8(5), 2 * 5 + 7);
        assert_eq!(asm::moves_stack_12(5), 3 * 5 + 7);
    }
}

/// The flash page where the constants end is also the first page of the code. Reads all of it
/// through both addresses, and compares it with what the ROM reads from flash.
fn check_shared_page() {
    const PAGE: usize = 0x1_0000;
    const CONSTANTS: usize = 0x3F40_0000;
    const CODE: usize = 0x400D_0000;
    unsafe extern "C" {
        static _constants_end: u8;
    }
    let page = (&raw const _constants_end as usize - CONSTANTS) / PAGE * PAGE;
    let slot = running_slot().expect("started from a slot");
    for at in (0..PAGE).step_by(256) {
        let mut words = [0u32; 64];
        // SAFETY: nothing else uses flash, and `words` is this long.
        unsafe {
            let from = LAYOUT.slot(slot) + (page + at) as u32;
            RomFlash::new().read_to(from, words.as_mut_ptr(), 256)
        }
        .unwrap();
        for (n, &word) in words.iter().enumerate() {
            let at = at + 4 * n;
            // SAFETY: both pages are mapped, and nothing writes to them.
            let read = unsafe {
                [CONSTANTS + page + at, CODE + at].map(|a| (a as *const u32).read_volatile())
            };
            assert_eq!(read, [word; 2], "at {at:#x} in the page");
        }
    }
}

fn main() -> ! {
    watchdog::start(5);
    let (mut failed, mut next) = kept();
    let reason = reset::reason();
    println!("start test {next}, reset reason: {reason:?}");
    if reason == Reset::RtcWatchdog {
        watchdog::stop();
        println!("start tests done, FAILED: the last one hung without a message");
        idle();
    }
    if next == 0 && reason == Reset::Software {
        // The first start is after a reset of the whole chip. So this one is after a panic in it.
        watchdog::stop();
        println!("start tests done, FAILED: the first start ended in a crash");
        idle();
    }
    check_statics();
    check_windows();
    if next == 0 {
        // Only once, because it takes a while.
        check_shared_page();
    }
    assert_eq!(black_box(1.5f32) * black_box(3.0), 4.5);

    if next > 0 && reason != Reset::Software {
        println!("FAIL: that was not the reset after a panic");
        failed |= 1 << (next - 1);
    }
    while CRASHES.get(next).is_some_and(|crash| skip(crash).is_some()) {
        next += 1;
    }
    if let Some(crash) = CRASHES.get(next) {
        // Counts as failed until the panic handler has seen the right message.
        keep(failed | 1 << next, next + 1);
        // Off is low.
        let _light = Output::new(LIGHT, false);
        LIGHT.set(true);
        println!("next: {}", crash.name);
        // The emulator has no pins.
        assert!(LIGHT.read() || reset::emulated(), "the output is not on");
        // SAFETY: it does something forbidden on purpose. The vectors must catch it.
        unsafe { (crash.run)() };
        panic!("nothing happened");
    }

    keep(0, 0);
    watchdog::stop();
    // It would not have got here otherwise.
    println!("pass constants and code in one flash page");
    let mut skipped = 0;
    for (i, crash) in CRASHES.iter().enumerate() {
        if let Some(why) = skip(crash) {
            println!("skip {}: the emulator {why}", crash.name);
            skipped += 1;
            continue;
        }
        let result = if failed & 1 << i == 0 { "pass" } else { "FAIL" };
        println!("{result} {}", crash.name);
    }
    match (failed, skipped) {
        (0, 0) => println!("start tests done, all passed"),
        (0, n) => println!("start tests done, {n} skipped, the others passed"),
        _ => println!("start tests done, FAILED"),
    }
    idle()
}

fn idle() -> ! {
    loop {
        core::hint::spin_loop();
    }
}
