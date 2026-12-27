//! Crashes in seven ways, one per reset, and reads each record back after its reset. In the end it
//! reads again all that the layout has room for.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

use core::{arch::asm, fmt::Write, hint::black_box, panic::PanicInfo};

use auris_boot::Flash;
use auris_chip_esp32::{
    flash::RomFlash,
    reset::{self, Reset},
    watchdog,
};
use auris_crash::{Kind, Record, Text};
use auris_kernel::*;
use auris_kernel_esp32::crash::{self, AREA};
use auris_runtime_esp32::println;

auris_runtime_esp32::entry!(main);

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
// These two switch by calling the kernel, and no interrupt helps.
thread!(CALLER, "caller", |cx| {
    for _ in 0..10 {
        cx.give_way();
    }
    panic!("after giving way");
});
thread!(PEER, "peer", |cx| {
    loop {
        cx.give_way();
    }
});
thread!(PANIC, "panic", |cx| {
    cx.sleep(Duration::from_millis(5));
    let list = [1, 2, 3];
    panic!("on purpose, {}", list[black_box(1)]);
});
thread!(FAULT, "fault", |cx| {
    cx.sleep(Duration::from_millis(5));
    // SAFETY: nothing is at this address, so the processor reports the read.
    let nothing = unsafe { black_box(0x8000_0000 as *const u32).read_volatile() };
    unreachable!("read {nothing}");
});
// Restarts, and the next start panics before it has looked at the last one. Nothing of this program
// or thread belongs in that record.
thread!(EARLY, "early", |cx| {
    cx.sleep(Duration::from_millis(5));
    // SAFETY: only this and the next start use it.
    unsafe { (&raw mut PANIC_EARLY).write_volatile(YES) };
    watchdog::reset()
});
const YES: u32 = 0x0EA7_1E57;
#[unsafe(link_section = ".rtc_slow.crash_test")]
static mut PANIC_EARLY: u32 = 0;

static VICTIM_STACK: Stack<4096> = Stack::new();
static VICTIM: Thread = Thread::new("victim", Priority::new(5), &VICTIM_STACK, |cx| {
    loop {
        cx.sleep(Duration::from_millis(60_000));
    }
});
// Damages what the kernel knows about the victim. Then the panic handler fails when it looks at the
// stacks, and the record still has to say why it all began.
thread!(DAMAGE, "damage", |cx| {
    cx.sleep(Duration::from_millis(5));
    unsafe extern "C" {
        static _bss_end: u32;
    }
    let wanted = &raw const VICTIM_STACK as u32;
    let here = &raw const wanted as usize;
    let own_stack = here - 4096..here + 4096;
    let mut found = 0;
    for at in (0x3FFC_0000..&raw const _bss_end as usize).step_by(4) {
        if own_stack.contains(&at) {
            continue;
        }
        // SAFETY: the main RAM. The program ends in a panic now, so nothing uses it any more.
        unsafe {
            if (at as *const u32).read_volatile() == wanted {
                (at as *mut u32).write_volatile(0x8000_0000);
                found += 1;
            }
        }
    }
    panic!("the real reason, {found} hits");
});
thread!(HANG, "hang", |cx| {
    cx.sleep(Duration::from_millis(5));
    // SAFETY: masks all interrupts to hang for good, which is the point.
    unsafe { asm!("rsil {0}, 5", out(reg) _) };
    loop {
        // SAFETY: nothing else runs any more.
        unsafe { (&raw mut HUNG_UNTIL).write_volatile(cx.now().as_micros() as u32) };
    }
});

/// The last sign of life, in microseconds. This memory keeps its contents when the watchdog resets.
#[unsafe(link_section = ".rtc_slow.crash_test")]
static mut HUNG_UNTIL: u32 = 0;
const LIMIT_SECONDS: u32 = 2;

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

fn main() -> ! {
    // SAFETY: only read and written here, and any content is valid.
    unsafe {
        if (&raw const PANIC_EARLY).read_volatile() == YES {
            (&raw mut PANIC_EARLY).write_volatile(0);
            panic!("before the last crash was collected");
        }
    }
    // SAFETY: nothing else uses flash commands, and the kernel has not started.
    let mut flash = unsafe { RomFlash::new() };
    if reset::reason() == Reset::PowerOn {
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

    static CRASHES: [&[&Thread]; 7] = [
        &[&OVERFLOW],
        &[&CALLER, &PEER],
        &[&PANIC],
        &[&FAULT],
        &[&EARLY],
        &[&DAMAGE, &VICTIM],
        &[&HANG],
    ];
    let wanted = [
        (Kind::Panic, "overflow", "overrun its stack"),
        (Kind::Panic, "caller", "after giving way"),
        (Kind::Panic, "panic", "on purpose, 2"),
        (Kind::Panic, "fault", "address 0x80000000"),
        (Kind::Panic, "", "before the last crash was collected"),
        (Kind::Panic, "damage", "the real reason, "),
        (Kind::Watchdog, "hang", "no sign of life"),
    ];
    let build = crash::own_build(&mut flash);
    let is_wanted = |record: Option<Record>, crash: usize| {
        let (kind, thread, message) = wanted[crash];
        record.is_some_and(|r| {
            let stack_known = r.stack.size == 4096 && (1..=4096).contains(&r.stack.used);
            let early = thread.is_empty();
            // Only an exception has an address, and says it in its text too.
            let at = r.address.is_some_and(|at| {
                let mut text = Text::<16>::EMPTY;
                let _ = write!(text, "at {at:#010x}");
                r.message.as_str().ends_with(text.as_str())
            });
            r.kind == kind
                && r.thread.as_str() == thread
                && r.message.as_str().contains(message)
                && r.build == if early { [0; 8] } else { build }
                && build != [0; 8]
                && stack_known == (kind == Kind::Panic && !early && thread != "damage")
                && at == (thread == "fault")
                && r.address.is_some() == at
        })
    };
    let latest = AREA.latest(&mut flash).unwrap();
    let count = latest.as_ref().map_or(0, |r| r.sequence as usize);
    if count > 0 && (count > CRASHES.len() || !is_wanted(latest, count - 1)) {
        watchdog::stop();
        let message = wanted.get(count - 1).map_or("no other crash", |w| w.2);
        println!("FAIL {message}");
        println!("crash tests done, FAILED");
        idle();
    }
    let emulated = reset::emulated();
    if let Some(threads) = CRASHES.get(count)
        // The last one needs the watchdog.
        && !(emulated && count == CRASHES.len() - 1)
    {
        watchdog::start(LIMIT_SECONDS);
        start(threads);
    }
    watchdog::stop();
    let mut passed = true;
    let sectors = AREA.sectors as usize;
    for (crash, (kind, thread, message)) in wanted.into_iter().enumerate() {
        if emulated && kind == Kind::Watchdog {
            println!("skip {thread}: the emulator has no RTC watchdog");
            continue;
        }
        if crash + sectors < count {
            // Checked above, after its reset.
            println!("pass {thread:?}, {message}, and a newer record is in its place now");
            continue;
        }
        let record = AREA.read(&mut flash, (crash % sectors) as u32).unwrap();
        let ok = is_wanted(record, crash);
        println!("{} {thread:?}, {message}", if ok { "pass" } else { "FAIL" });
        passed &= ok;
    }
    // The watchdog's clock is not exact, and differs between chips.
    // SAFETY: only read here, and any content is valid.
    let us = unsafe { (&raw const HUNG_UNTIL).read_volatile() };
    let limit = LIMIT_SECONDS * 1_000_000;
    let ok = (limit / 4 * 3..limit / 2 * 3).contains(&us);
    if emulated {
        println!("skip time of the watchdog: the emulator has no RTC watchdog");
    } else {
        println!(
            "{} watchdog after {us} us instead of {limit}",
            if ok { "pass" } else { "FAIL" }
        );
        passed &= ok;
    }
    println!(
        "crash tests done, {}",
        match (passed, emulated) {
            (false, _) => "FAILED",
            (true, true) => "2 skipped, the others passed",
            (true, false) => "all passed",
        }
    );
    idle()
}

fn idle() -> ! {
    loop {
        core::hint::spin_loop();
    }
}
