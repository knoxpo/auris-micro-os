//! Crashes in three ways, one per reset, then reads the records back.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

use core::{arch::asm, hint::black_box, panic::PanicInfo};

use auris_boot::Flash;
use auris_chip_esp32::{console::Console, flash::RomFlash, watchdog};
use auris_crash::Kind;
use auris_kernel::*;
use auris_kernel_esp32::crash::{self, AREA};
use esp_hal::{
    main,
    rtc_cntl::{SocResetReason, reset_reason},
    system::Cpu,
};
use esp_println::println;

esp_bootloader_esp_idf::esp_app_desc!();

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    crash::on_panic(info)
}

macro_rules! thread {
    ($thread:ident, $name:literal, $entry:expr) => {
        static $thread: Thread = {
            static STACK: Stack<4096> = Stack::new();
            Thread::new($name, Priority::new(5), &STACK, $entry)
        };
    };
}

thread!(OVERFLOW, "overflow", |cx| {
    cx.sleep(Duration::from_millis(5));
    // Reaches the guard at the bottom of the stack, but not beyond it.
    deeper(&cx, 0);
    unreachable!("the overflow was not noticed");
});
thread!(PANIC, "panic", |cx| {
    cx.sleep(Duration::from_millis(5));
    let list = [1, 2, 3];
    panic!("on purpose, {}", list[black_box(1)]);
});
thread!(HANG, "hang", |cx| {
    cx.sleep(Duration::from_millis(5));
    // SAFETY: masks all interrupts to hang for good, which is the point.
    unsafe { asm!("rsil {0}, 5", out(reg) _) };
    loop {
        core::hint::spin_loop();
    }
});

#[inline(never)]
fn deeper(cx: &ThreadCx, depth: u32) -> u32 {
    let here = black_box([depth; 16]);
    let index = (0..MAX_THREADS).find(|&i| info(i).is_some_and(|t| t.name == "overflow"));
    let used = index.and_then(info).map_or(0, |t| t.stack_used);
    if used >= 4096 - 16 {
        cx.sleep(Duration::from_millis(1));
        return here[0];
    }
    deeper(cx, depth + 1) + here[3]
}

#[main]
fn main() -> ! {
    let _peripherals = esp_hal::init(esp_hal::Config::default());
    Console::set_clock(80_000_000);
    // SAFETY: nothing else uses flash commands, and the kernel has not started.
    let mut flash = unsafe { RomFlash::new() };
    if reset_reason(Cpu::ProCpu) == Some(SocResetReason::ChipPowerOn) {
        println!("first start, clearing old records");
        for sector in 0..AREA.sectors {
            flash
                .erase_sector(AREA.start + sector * AREA.sector_size)
                .unwrap();
        }
    }
    // SAFETY: as above.
    match unsafe { crash::collect(&mut flash) } {
        Ok(new) => println!("new record: {new:?}"),
        Err(e) => println!("FAIL storing the record: {e:?}"),
    }

    static CRASHES: [[&Thread; 1]; 3] = [[&OVERFLOW], [&PANIC], [&HANG]];
    let count = AREA
        .latest(&mut flash)
        .unwrap()
        .map_or(0, |r| r.sequence as usize);
    if let Some(threads) = CRASHES.get(count) {
        watchdog::start(1);
        start(threads);
    }
    let mut passed = true;
    let wanted = [
        (Kind::Panic, "overflow", "overrun its stack"),
        (Kind::Panic, "panic", "on purpose, 2"),
        (Kind::Watchdog, "hang", "no sign of life"),
    ];
    for (sector, (kind, thread, message)) in (0..).zip(wanted) {
        let ok = AREA.read(&mut flash, sector).unwrap().is_some_and(|r| {
            r.kind == kind && r.thread.as_str() == thread && r.message.as_str().contains(message)
        });
        println!("{} {thread}", if ok { "pass" } else { "FAIL" });
        passed &= ok;
    }
    println!(
        "crash tests done, {}",
        if passed { "all passed" } else { "FAILED" }
    );
    loop {
        core::hint::spin_loop();
    }
}
