//! Core 1: starts it, parks it while flash is written, and stops it in a crash and at a restart.
//! `auris_kernel_esp32::second_core` is what programs use.
//!
//! **Only core 0 uses the registers from 3FF00000 to 3FF1EFFF.** If both cores do at the same time,
//! an access can get lost, which is fault 3.16 in Espressif's list. So core 0 does all the work here,
//! and core 1 answers through RAM. Core 1 only touches them once it has stopped core 0 for good.
//!
//! Where the facts are from: `[IDF]` is the source of ESP-IDF v5.4, `[PAC]` the register list `esp32`
//! 0.43.0, `[HAL]` the source of esp-hal 1.3.0. They were not compared with the reference manual yet.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};

use crate::{clock, cpu, interrupt::Source, reg, reset, timer, watchdog};

/// Bit 0 holds core 1 in reset, and is set after a reset of the chip. [IDF], [PAC]
const RESET: usize = 0x3FF0_002C;
/// Bit 0 is the clock of core 1. [IDF], [PAC]
const CLOCK: usize = 0x3FF0_0030;
/// Bit 0 makes core 1 stand still. Not the same as [`STALL_LOW`]. [IDF], [PAC]
const RUN_STALL: usize = 0x3FF0_0034;
/// Where the ROM of core 1 jumps to. [IDF], [PAC]
const FIRST_ADDRESS: usize = 0x3FF0_0038;
/// Cache of core 1. The three registers have the same bits as those of core 0 in `flash`. [IDF], [PAC]
const CACHE_CONTROL: usize = 0x3FF0_0058;
const CACHE_MASK: usize = 0x3FF0_005C;
const CACHE_STATE: usize = 0x3FF0_0418;
const CACHE_ENABLE: u32 = 1 << 3;
/// Set while the page table changes. [IDF]
const PAGES_CHANGE: u32 = 1 << 13;
/// The mask of core 0. Its lowest six bits block one kind of address each. [IDF], [PAC]
const CACHE_MASK_0: usize = 0x3FF0_0044;
/// The flash pages of core 0 and core 1, and how many entries each table has. [IDF]
const PAGE_TABLES: [usize; 2] = [0x3FF1_0000, 0x3FF1_2000];
const PAGES: usize = 2048;
/// The interrupt routes of core 1, one for each source. [PAC]
const ROUTES: usize = 0x3FF0_0218;
const SOURCES: usize = 69;
/// The line that stands for no interrupt, because the timer inside the core has it. [IDF]
const NO_LINE: u32 = 6;

/// The two halves of a pattern that makes a core stand still at any instruction. They stay through a
/// restart by software. Core 1 has bits 0 to 1 and 20 to 25, core 0 bits 2 to 3 and 26 to 31. [IDF], [HAL]
const STALL_LOW: usize = 0x3FF4_8000;
const STALL_HIGH: usize = 0x3FF4_80AC;
const STALL_LOW_BOTH: u32 = 0xF;
/// In [`STALL_LOW`] too: a reset of core 0 alone, and one of the whole chip. [IDF]
const RESET_CORE_0: u32 = 1 << 5;
const RESET_CHIP: u32 = 1 << 31;

const ROM_CACHE_FLUSH: usize = 0x4000_9A14;

/// The interrupt line that parks core 1. It has level 4, so `cpu::mask` on core 1 does not hold it up.
pub const PARK_LINE: u32 = 25;
const PARK_REQUEST: Source = Source::SOFTWARE[1];

/// Core 1 has 1 second to start, and 10 ms to park.
pub const START_US: u64 = 1_000_000;
const PARK_US: u64 = 10_000;

/// How the cores agree on a stop. Core 0 raises `request` by one. The handler in `auris-runtime-esp32`
/// copies it to `answer` and stays in RAM until `go` is equal to it. With numbers instead of flags, an
/// answer to the stop before can never pass for one to this stop. The handler knows this layout.
#[repr(C)]
pub struct Park {
    request: AtomicU32,
    answer: AtomicU32,
    go: AtomicU32,
    /// The handler keeps two registers here.
    kept: [AtomicU32; 2],
}
pub static PARK: Park = Park {
    request: AtomicU32::new(0),
    answer: AtomicU32::new(0),
    go: AtomicU32::new(0),
    kept: [const { AtomicU32::new(0) }; 2],
};

/// Core 1 is out of reset, so it may be running anything.
static RELEASED: AtomicBool = AtomicBool::new(false);
/// Core 1 takes the interrupt that parks it.
static UP: AtomicBool = AtomicBool::new(false);
/// Which core crashes or restarts the chip, as one of [`MARKS`]. Not a small number, because the crash may
/// have come from overwritten memory.
static ENDING: AtomicU32 = AtomicU32::new(0);
const MARKS: [u32; 2] = [0xE4D0_C0E0, 0xE4D1_C0E1];

/// Whether core 1 was let go. It stays so until a crash or a restart.
pub fn is_released() -> bool {
    RELEASED.load(SeqCst)
}

/// Whether core 1 runs and can be parked.
pub fn is_up() -> bool {
    UP.load(SeqCst)
}

/// Core 1 calls this once it takes [`PARK_LINE`].
pub fn set_up() {
    UP.store(true, SeqCst);
}

/// Lets core 1 go. The ROM of core 1 then jumps to `entry`.
///
/// # Safety
/// Once, on core 0, in a thread. `entry` must be in RAM, and need no stack.
pub unsafe fn release(entry: usize) {
    // SAFETY: core 1 is still in reset, so nobody else uses its cache, tables and routes. The page
    // table of core 0 never changes after the bootloader.
    unsafe {
        reg::write(CACHE_CONTROL, reg::read(CACHE_CONTROL) & !CACHE_ENABLE);
        reg::write(CACHE_MASK, reg::read(CACHE_MASK) | PAGES_CHANGE);
        for entry in 0..PAGES {
            let [from, to] = PAGE_TABLES.map(|table| table + 4 * entry);
            reg::write(to, reg::read(from));
        }
        // After the table, as in [IDF]. The other way round, the emulator shows core 1 what was there before.
        flush();
        // What core 0 may read through its cache, core 1 may too. After a reset, all of it is blocked.
        let mask = reg::read(CACHE_MASK) & !(PAGES_CHANGE | 0x3F);
        reg::write(CACHE_MASK, mask | reg::read(CACHE_MASK_0) & 0x3F);
        for source in 0..SOURCES {
            reg::write(ROUTES + 4 * source, NO_LINE);
        }
        PARK_REQUEST.clear();
        reg::write(ROUTES + 4 * PARK_REQUEST.number(), PARK_LINE);
    }
    // SAFETY: as above. Nothing gets in between, so a flash window finds core 1 either in reset or on its
    // way to an answer.
    cpu::masked(|| unsafe {
        // A program before this one may have stopped core 1 with this pattern.
        reg::write(STALL_HIGH, reg::read(STALL_HIGH) & !(0x3F << 20));
        reg::write(STALL_LOW, reg::read(STALL_LOW) & !3);
        cache_on();
        reg::write(FIRST_ADDRESS, entry as u32);
        reg::write(CLOCK, reg::read(CLOCK) | 1);
        // In the emulator, a restart leaves core 1 in the middle of the program before, only standing still. So
        // it is reset once before it may run. The chip has it in reset here, and the rest is the order of [IDF].
        let reset = || {
            reg::write(RESET, reg::read(RESET) | 1);
            reg::write(RESET, reg::read(RESET) & !1);
        };
        reset();
        reg::write(RUN_STALL, reg::read(RUN_STALL) & !1);
        RELEASED.store(true, SeqCst);
        reset();
    });
}

/// Stops core 1 in RAM and switches its cache off, for as long as flash is written. Does nothing if
/// core 1 was never let go. Core 0 calls it, with thread switches held back: that way only one thread at a
/// time can be between this and [`unpark`].
///
/// # Panics
/// If core 1 does not answer within 10 ms. It gets 1 second while it still starts, and in the emulator. Only
/// code that masks every interrupt can cause that.
pub fn park() {
    if !is_released() {
        return;
    }
    let ticket = PARK.request.load(SeqCst).wrapping_add(1);
    let start = timer::now();
    PARK.request.store(ticket, SeqCst);
    PARK_REQUEST.raise();
    // SAFETY: reading the state changes nothing. 1 means that no fetch is on its way.
    while PARK.answer.load(SeqCst) != ticket || unsafe { state() } != 1 {
        let took = timer::now() - start;
        // In the emulator the cores take turns of 100 ms, so this core may have to wait that long.
        let patient = !is_up() || took > PARK_US && reset::emulated();
        assert!(
            took <= if patient { START_US } else { PARK_US },
            "core 1 did not park in time, so flash cannot be used"
        );
    }
    PARK_REQUEST.clear();
    // SAFETY: core 1 stays in RAM until `unpark`.
    unsafe { reg::write(CACHE_CONTROL, reg::read(CACHE_CONTROL) & !CACHE_ENABLE) };
}

/// Lets core 1 go on after [`park`]. Its cache starts empty, because flash may have changed.
pub fn unpark() {
    if !is_released() {
        return;
    }
    // SAFETY: core 1 is still in RAM.
    unsafe {
        flush();
        cache_on();
    }
    PARK.go.store(PARK.request.load(SeqCst), SeqCst);
}

/// Whether one core crashes or restarts the chip, and has stopped the other one.
pub fn is_ending() -> bool {
    ENDING.load(SeqCst) != 0
}

/// Stops the other core for good, for a crash or a restart, and gives the rest 2 seconds. If both cores
/// call this at once, the first one goes on and the other one never returns. May be called again.
///
/// It takes no lock and does not wait, because the other core may be anywhere.
pub fn take_over() {
    // SAFETY: masks everything, for good.
    unsafe { core::arch::asm!("rsil {0}, 5", out(reg) _) };
    let me = cpu::number();
    let before = ENDING.compare_exchange(0, MARKS[me], SeqCst, SeqCst);
    if before == Err(MARKS[1 - me]) {
        loop {
            core::hint::spin_loop();
        }
    }
    // First, in case anything below fails. [IDF] has the same order.
    watchdog::start(2);
    if me == 0 {
        if is_released() {
            // Better than the pattern: it leaves nothing behind for the next start, and a core that is
            // stopped inside `s32c1i` could keep a part of the RAM locked. [IDF]
            // SAFETY: core 1 never runs again in this program.
            unsafe {
                reg::write(RESET, reg::read(RESET) | 1);
                // The emulator does not hold a core in reset, only in this.
                reg::write(RUN_STALL, reg::read(RUN_STALL) | 1);
                reg::read(RUN_STALL);
            }
        }
    } else {
        // SAFETY: core 0 never runs again in this program. It has no other switch, so only the pattern
        // is left. Core 1 runs, so core 0 has no flash window open.
        unsafe {
            reg::write(
                STALL_HIGH,
                reg::read(STALL_HIGH) & !(0x3F << 26) | 0x21 << 26,
            );
            reg::write(STALL_LOW, reg::read(STALL_LOW) & !(3 << 2) | 2 << 2);
            reg::read(STALL_LOW);
        }
    }
}

/// Resets the chip. Core 1 is in reset or runs this, and core 0 must run again in the end.
pub(crate) fn restart() -> ! {
    // If the reset below fails. A short time would stay armed after it.
    watchdog::start(5);
    // The ROM expects the crystal, and this reset leaves the clock as it is. The other core stands still.
    clock::use_crystal();
    // SAFETY: `take_over` came before this.
    unsafe { last_step() }
}

/// In RAM, because it switches the cache off that core 1 may be running from. The ROM loads the bootloader
/// into the RAM of that cache.
///
/// # Safety
/// The other core must stand still, for good.
#[inline(never)]
#[unsafe(link_section = ".rwtext.auris.last_step")]
unsafe extern "C" fn last_step() -> ! {
    // SAFETY: promised by the caller. Nothing after the reset matters.
    unsafe {
        // A fetch that this core has begun must end first. Core 1 in reset begins none.
        while cpu::number() == 1 && state() != 1 {}
        reg::write(CACHE_CONTROL, reg::read(CACHE_CONTROL) & !CACHE_ENABLE);
        reg::read(CACHE_CONTROL);
        // In one write, so that core 0 does not go on with the old program.
        let rest = reg::read(STALL_LOW) & !STALL_LOW_BOTH;
        reg::write(STALL_LOW, rest | RESET_CORE_0 | RESET_CHIP);
    }
    loop {
        core::hint::spin_loop();
    }
}

/// Ends the program if core 1 uses what is made for core 0. Masking interrupts keeps nobody away there: the
/// other core goes on. After a crash the other core stands still, so then it is allowed.
#[inline(always)]
pub fn only_core_0() {
    if cpu::number() == 1 && !is_ending() {
        refuse();
    }
}

#[cold]
#[inline(never)]
fn refuse() -> ! {
    panic!("core 1 cannot use the kernel, a driver or flash");
}

/// # Safety
/// Only core 0, or core 1 when core 0 stands still.
#[inline(always)]
unsafe fn state() -> u32 {
    // SAFETY: promised by the caller.
    unsafe { reg::read(CACHE_STATE) >> 7 & 0xFFF }
}

/// # Safety
/// Core 1 must not be running from flash.
unsafe fn flush() {
    // SAFETY: promised by the caller, and this is the function's fixed entry point in the ROM.
    unsafe { core::mem::transmute::<usize, unsafe extern "C" fn(i32)>(ROM_CACHE_FLUSH)(1) };
}

/// # Safety
/// The pages must be mapped.
unsafe fn cache_on() {
    // SAFETY: promised by the caller. Reading back waits for the write.
    unsafe {
        reg::write(CACHE_CONTROL, reg::read(CACHE_CONTROL) | CACHE_ENABLE);
        while reg::read(CACHE_CONTROL) & CACHE_ENABLE == 0 {}
    }
}
