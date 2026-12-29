//! Core 1: starts it, parks it while flash is written, and stops it in a crash and at a restart.
//! `auris_kernel_esp32::second_core` is what programs use.
//!
//! **Only core 0 uses the registers from 3FF00000 to 3FF1EFFF.** If both cores do at the same time,
//! an access can get lost, which is fault 3.16 in Espressif's list. So core 0 does all the work here,
//! and core 1 answers through RAM. Core 1 only touches them once it has stopped core 0 for good.
//! `reg::read` and `reg::write` check that for every register of this chip that Auris uses.
//!
//! Where the facts are from: `[IDF]` is the source of ESP-IDF v5.4, `[PAC]` the register list `esp32`
//! 0.43.0, `[HAL]` the source of esp-hal 1.3.0. They were not compared with the reference manual yet.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};

use crate::{clock, cpu, interrupt::Source, reg, reset, timer, two_cores, watchdog};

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
/// The interrupt routes of core 0 and core 1, one for each source. [PAC]
const ROUTES_0: usize = 0x3FF0_0104;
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
/// The request that raises it, with its place in the table of routes and its register. [PAC] Programs know it as this
/// source, and [`check_source`] keeps them away from it.
const PARK_SOURCE: Source = Source::SOFTWARE[1];
const PARK_ROUTE: usize = 4 * 25;
const PARK_REQUEST: usize = 0x3FF0_00E0;

/// The interrupt line for the repair of fault 3.15, on both cores. Level 4, so that a critical section does not
/// hold it up.
pub const REPAIR_LINE: u32 = 24;
/// Timer 0 of timer group 1 raises it. [PAC] No other part of Auris uses that group.
pub const REPAIR_TIMER: usize = 0x3FF6_0000;
const REPAIR_ROUTE: usize = 4 * 18;
const REPAIR_LOAD_LOW: usize = REPAIR_TIMER + 0x18;
const REPAIR_LOAD_HIGH: usize = REPAIR_TIMER + 0x1C;
const REPAIR_ALARM_HIGH: usize = REPAIR_TIMER + 0x14;
const REPAIR_ENABLE: usize = REPAIR_TIMER + 0x98;
/// These are in reach of one instruction in the handler.
pub const REPAIR_ALARM_LOW: usize = 0x10;
pub const REPAIR_LOAD: usize = 0x20;
pub const REPAIR_RAW: usize = 0x9C;
pub const REPAIR_CLEAR: usize = 0xA4;
/// Enabled, counts up in microseconds, and the alarm interrupts by level. The second one sets an alarm too.
pub const REPAIR_IDLE: u32 = 1 << 31 | 1 << 30 | (clock::PERIPHERAL_HZ / 1_000_000) << 13 | 1 << 11;
pub const REPAIR_ARMED: u32 = REPAIR_IDLE | 1 << 10;
/// The repair comes this often, as in [IDF].
pub const REPAIR_US: u32 = 20_000;
const PERIPHERAL_CLOCKS: usize = 0x3FF0_00C0;
const PERIPHERAL_RESETS: usize = 0x3FF0_00C4;
const TIMER_GROUP_1: u32 = 1 << 15;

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

/// How the cores take turns in the repair of fault 3.15. Three of the four paths from the cores to their caches
/// can miss in the same set at the same moment, and then both cores stand still. An interrupt takes a core away
/// from its access, but both would try again together. So one after the other gets time alone:
///
/// 1. The timer brings both cores to a handler in RAM, and they wait there until nothing is on its way to flash.
/// 2. Core 1 goes on with its program, and core 0 waits in its handler.
/// 3. The timer brings core 1 back. Now core 0 goes on, and core 1 waits.
///
/// That is the repair in Espressif's list of faults. The handlers are in `auris-runtime-esp32`, and know this layout.
#[repr(C)]
pub struct Repair {
    /// Core 0 raises it by one for stage 1, to an even number, and for stage 3, to an odd one.
    visit: AtomicU32,
    /// Core 1 is in its handler because of this visit.
    arrived: AtomicU32,
    /// Core 1 may go on after this visit.
    go: AtomicU32,
    done: AtomicU32,
    /// Core 1 did not come in time. It does so while it still starts, and in the emulator.
    missed: AtomicU32,
    /// The handler of core 0 keeps four registers here.
    kept: [AtomicU32; 4],
}
pub static REPAIR: Repair = Repair {
    visit: AtomicU32::new(1),
    arrived: AtomicU32::new(1),
    go: AtomicU32::new(1),
    done: AtomicU32::new(0),
    missed: AtomicU32::new(0),
    kept: [const { AtomicU32::new(0) }; 4],
};

/// How often the repair of fault 3.15 ran, and how often core 1 did not come to it.
pub fn repairs() -> [u32; 2] {
    [&REPAIR.done, &REPAIR.missed].map(|count| count.load(SeqCst))
}

/// Starts the timer of the repair, or stops it for a test without the repair.
///
/// # Safety
/// On core 0. Without the repair, both cores can stand still for ever.
pub unsafe fn set_repair(on: bool) {
    // SAFETY: only this module and its handler use the timer. The registers for clock and reset keep their other
    // bits.
    cpu::masked_whole(|| unsafe {
        reg::write(
            PERIPHERAL_CLOCKS,
            reg::read(PERIPHERAL_CLOCKS) | TIMER_GROUP_1,
        );
        reg::write(
            PERIPHERAL_RESETS,
            reg::read(PERIPHERAL_RESETS) & !TIMER_GROUP_1,
        );
        reg::write(REPAIR_TIMER, 0);
        reg::write(REPAIR_LOAD_LOW, 0);
        reg::write(REPAIR_LOAD_HIGH, 0);
        reg::write(REPAIR_TIMER + REPAIR_LOAD, 1);
        reg::write(REPAIR_ALARM_HIGH, 0);
        reg::write(REPAIR_TIMER + REPAIR_ALARM_LOW, REPAIR_US);
        reg::write(REPAIR_TIMER + REPAIR_CLEAR, 1);
        reg::write(REPAIR_ENABLE, reg::read(REPAIR_ENABLE) & !1 | u32::from(on));
        reg::write(REPAIR_TIMER, if on { REPAIR_ARMED } else { 0 });
        reg::read(REPAIR_TIMER);
    });
}

/// Core 1 is out of reset, so it may be running anything.
static RELEASED: AtomicBool = AtomicBool::new(false);
/// Core 1 takes the interrupt that parks it.
static UP: AtomicBool = AtomicBool::new(false);
/// Which core crashes or restarts the chip, as one of `two_cores::MARKS`.
static ENDING: AtomicU32 = AtomicU32::new(0);
/// How many flash windows are open, one inside another. Only the thread that has opened them changes it.
static WINDOWS: AtomicU32 = AtomicU32::new(0);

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
///
/// # Panics
/// Inside a flash window, or if the program already uses the interrupt that core 1 needs.
pub unsafe fn release(entry: usize) {
    assert!(
        WINDOWS.load(SeqCst) == 0,
        "core 1 cannot start inside a flash window"
    );
    let lines: u32;
    // SAFETY: reading both changes nothing.
    let line = unsafe {
        core::arch::asm!("rsr.intenable {0}", out(reg) lines);
        reg::read(ROUTES_0 + PARK_ROUTE) & 31
    };
    assert!(
        lines >> line & 1 == 0,
        "core 1 needs Source::SOFTWARE[1], but the program has connected it"
    );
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
        reg::write(PARK_REQUEST, 0);
        reg::write(ROUTES + PARK_ROUTE, PARK_LINE);
        reg::write(ROUTES + REPAIR_ROUTE, REPAIR_LINE);
        reg::write(ROUTES_0 + REPAIR_ROUTE, REPAIR_LINE);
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
    // The emulator does not have the fault. It runs one core at a time, so the cores would only wait for each other.
    // SAFETY: this is core 0, and the runtime has handlers for the line on both cores.
    unsafe { set_repair(!reset::emulated()) };
}

/// Stops core 1 in RAM and switches its cache off, for as long as flash is written. Does nothing if
/// core 1 was never let go, or inside another window. Core 0 calls it, with thread switches held back: that way
/// only one thread at a time can be between this and [`unpark`].
///
/// # Panics
/// If core 1 does not answer within 10 ms. It gets 1 second while it still starts, and in the emulator. Only
/// code that masks every interrupt can cause that.
pub fn park() {
    let around = WINDOWS.load(SeqCst);
    WINDOWS.store(around + 1, SeqCst);
    if around != 0 || !is_released() {
        return;
    }
    let ticket = PARK.request.load(SeqCst).wrapping_add(1);
    let start = timer::now();
    PARK.request.store(ticket, SeqCst);
    // SAFETY: only this module uses the request.
    unsafe { reg::write(PARK_REQUEST, 1) };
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
    // SAFETY: as above, and core 1 stays in RAM until `unpark`.
    unsafe {
        reg::write(PARK_REQUEST, 0);
        reg::write(CACHE_CONTROL, reg::read(CACHE_CONTROL) & !CACHE_ENABLE);
    }
}

/// Lets core 1 go on after [`park`], at the end of the outermost window. Its cache starts empty, because flash
/// may have changed.
pub fn unpark() {
    let around = WINDOWS.load(SeqCst) - 1;
    WINDOWS.store(around, SeqCst);
    if around != 0 || !is_released() {
        return;
    }
    // SAFETY: core 1 is still in RAM.
    unsafe {
        flush();
        cache_on();
    }
    PARK.go.store(PARK.request.load(SeqCst), SeqCst);
}

/// Marks the crash or restart as that of this core, and masks all its interrupts for good. False if the other core
/// was first. Then this core must do nothing more. [`take_over`] calls it. Alone, it is only for a test of what
/// the second one does.
pub fn claim() -> bool {
    // Masking is not enough: `cpu::mask` sets level 3, also if it was 5 before. Then core 1 would come to the repair of
    // fault 3.15 and wait there for a core 0 that is gone.
    // SAFETY: masks everything, for good.
    unsafe {
        core::arch::asm!("rsil {0}, 5", "wsr.intenable {1}", "rsync", out(reg) _, in(reg) 0);
    }
    two_cores::claim(&ENDING, cpu::number())
}

/// Stops the other core for good, for a crash or a restart, and gives the rest 2 seconds. If both cores
/// call this at once, the first one goes on and the other one never returns. May be called again.
///
/// It takes no lock and does not wait, because the other core may be anywhere.
pub fn take_over() {
    if !claim() {
        loop {
            core::hint::spin_loop();
        }
    }
    // First, in case anything below fails. [IDF] has the same order.
    watchdog::start(2);
    if cpu::number() == 0 {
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
        // SAFETY: core 0 never runs again in this program. It has no switch that holds it in reset, so only the
        // pattern is left. Core 1 runs, so core 0 has no flash window open.
        unsafe {
            reg::write(
                STALL_HIGH,
                reg::read(STALL_HIGH) & !(0x3F << 26) | 0x21 << 26,
            );
            // The pattern is complete with this write, and in the same one core 0 is reset. With the pattern alone,
            // core 1 hung at its next access if core 0 was inside `s32c1i`: 30 of 150 times on the board.
            let rest = reg::read(STALL_LOW) & !(3 << 2);
            reg::write(STALL_LOW, rest | 2 << 2 | RESET_CORE_0);
            reg::read(STALL_LOW);
        }
    }
    // Again, now that this core is alone. Until just now, the other one could feed the watchdog, and lock its registers
    // in the middle of the first start.
    watchdog::start(2);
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
/// other core goes on. Once core 1 has failed or restarts the chip, it stops core 0, so then it is allowed.
#[inline(always)]
#[track_caller]
pub fn only_core_0() {
    if cpu::number() == 1 {
        refuse_core_1();
    }
}

/// [`only_core_0`] for the registers of fault 3.16.
#[inline(always)]
#[track_caller]
pub(crate) fn check_register(address: usize) {
    if (0x3FF0_0000..0x3FF1_F000).contains(&address) {
        only_core_0();
    }
}

/// Ends the program if it uses the request that stops core 1. Raised by anybody else, core 1 would stand still, or a
/// flash write would lose its stop.
#[inline(always)]
#[track_caller]
pub(crate) fn check_source(source: Source) {
    if source == PARK_SOURCE && is_released() {
        refuse_source();
    }
}

#[cold]
#[inline(never)]
#[track_caller]
fn refuse_source() -> ! {
    panic!("core 1 has Source::SOFTWARE[1] for itself");
}

/// Apart, so that each check is only three instructions. In RAM, because `last_step` gets here with the cache off.
#[cold]
#[inline(never)]
#[track_caller]
#[unsafe(link_section = ".rwtext.auris.refuse_core_1")]
fn refuse_core_1() {
    if two_cores::is_refused(ENDING.load(SeqCst)) {
        panic!("core 1 cannot use the kernel, a driver or flash");
    }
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
