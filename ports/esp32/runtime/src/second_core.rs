//! The first instructions of core 1, the handler that parks it, and the repair of the chip's fault 3.15.
//!
//! Core 1 uses the vectors of core 0. Those for full and empty register windows work on any core, a fault
//! goes to a stack of its own in `vectors.rs`, and level 4 is only for the handlers here. No other
//! interrupt is enabled on core 1.

use core::{
    arch::{asm, global_asm},
    sync::atomic::{AtomicUsize, Ordering::SeqCst},
};

use auris_chip_esp32::second_core::{
    self as chip, PARK, PARK_LINE, REPAIR, REPAIR_ALARM_LOW, REPAIR_ARMED, REPAIR_CLEAR,
    REPAIR_LINE, REPAIR_LOAD, REPAIR_RAW, REPAIR_TIMER, REPAIR_US,
};

use crate::{
    fault::{self, Guarded},
    vectors::RUNNING,
};

/// The stack of core 1 begins and ends on a multiple of this.
pub const STACK_ALIGN: usize = fault::GUARD;

static STACK_BOTTOM: AtomicUsize = AtomicUsize::new(0);
static STACK_TOP: AtomicUsize = AtomicUsize::new(0);
static WORK: AtomicUsize = AtomicUsize::new(0);

global_asm!(
    "
    // The ROM of core 1 jumps here, with a stack of its own. As in `_start`, but in RAM, and with the stack
    // that the program gave. Nothing here needs it before.
    .section .rwtext.auris_start_1,\"ax\",@progbits
    .literal .Lauris_start_1_vectors, auris_vectors
    .literal .Lauris_start_1_stack, {stack_top}
    .literal .Lauris_start_1_state, {running}
    .literal .Lauris_start_1_rust, {rust}
    .literal .Lauris_start_1_lines, {lines}
    .global auris_start_1
    .p2align 2
    .type auris_start_1,@function
auris_start_1:
    movi    a2, {masked}
    wsr.ps  a2
    rsync
    movi    a2, 0
    wsr.lcount a2
    wsr.windowbase a2
    rsync
    movi    a2, 1
    wsr.windowstart a2
    rsync
    movi    a2, 0
    wsr.intenable a2
    movi    a2, 1
    wsr.cpenable a2
    l32r    a2, .Lauris_start_1_vectors
    wsr.vecbase a2
    l32r    a2, .Lauris_start_1_stack
    l32i    a1, a2, 0
    movi    a0, 0
    l32r    a2, .Lauris_start_1_lines
    wsr.intenable a2            // before the first code from flash, which needs the repair
    l32r    a2, .Lauris_start_1_state
    wsr.ps  a2
    rsync
    l32r    a2, .Lauris_start_1_rust
    callx4  a2
    .size auris_start_1, . - auris_start_1

    // Level 4. The vector has put a0 in EXCSAVE4. A core can be anywhere in its program, also in the vector of a
    // full window, so this uses no stack and no other register than those that it puts back.
    .section .rwtext.auris_level_4,\"ax\",@progbits
    .literal .Lauris_park, {park}
    .literal .Lauris_repair, {repair}
    .literal .Lauris_repair_timer, {timer}
    .literal .Lauris_repair_armed, {armed}
    .literal .Lauris_repair_us, {period}
    .global auris_level_4
    .p2align 2
    .type auris_level_4,@function
auris_level_4:
    rsr.prid a0
    bbci    a0, 13, .Lauris_level_4_core_0
    j       .Lauris_level_4_core_1

    // Core 0. Only the timer gets here. `Repair` in the chip package has the three stages.
    // Waits until core 1 has come for visit a2, for up to 21 us. A miss in its cache takes a few.
    .macro  auris_repair_wait
    rsr.ccount a3
1:  memw
    l32i    a4, a0, 4
    beq     a4, a2, 2f
    rsr.ccount a4
    sub     a4, a4, a3
    addmi   a4, a4, -5120
    bltz    a4, 1b
    j       .Lauris_repair_missed
2:
    .endm

.Lauris_level_4_core_0:
    l32r    a0, .Lauris_repair
    s32i    a2, a0, 20
    s32i    a3, a0, 24
    s32i    a4, a0, 28
    s32i    a5, a0, 32
    l32i    a2, a0, 0
    movi    a3, 1
    or      a2, a2, a3
    addi    a2, a2, 1
    s32i    a2, a0, 0           // stage 1, an even number
    auris_repair_wait
    // Until nothing is on its way to flash: 4.25 us with 40 MHz and two data lines, by the formula in ESP-IDF.
    rsr.ccount a3
3:  rsr.ccount a4
    sub     a4, a4, a3
    addmi   a4, a4, -1280
    bltz    a4, 3b
    // Stage 2. The timer comes again after 7 us, which core 1 has for itself.
    l32r    a5, .Lauris_repair_timer
    movi    a3, 1
    s32i    a3, a5, {load}
    movi    a4, 7
    s32i    a4, a5, {alarm}
    s32i    a3, a5, {clear}
    l32r    a4, .Lauris_repair_armed
    s32i    a4, a5, 0
    memw
    l32i    a4, a5, 0           // waits until the interrupt is gone
    s32i    a2, a0, 8
4:  memw
    l32i    a4, a5, {raw}
    bbci    a4, 0, 4b
    addi    a2, a2, 1           // stage 3, an odd number
    s32i    a2, a0, 0
    auris_repair_wait
    l32i    a4, a0, 12
    addi    a4, a4, 1
    s32i    a4, a0, 12
.Lauris_repair_end:
    l32r    a5, .Lauris_repair_timer
    movi    a3, 1
    s32i    a3, a5, {load}
    l32r    a4, .Lauris_repair_us
    s32i    a4, a5, {alarm}
    s32i    a3, a5, {clear}
    l32r    a4, .Lauris_repair_armed
    s32i    a4, a5, 0
    memw
    l32i    a4, a5, 0
    l32i    a2, a0, 20
    l32i    a3, a0, 24
    l32i    a4, a0, 28
    l32i    a5, a0, 32
    rsr.excsave4 a0
    rfi     4
.Lauris_repair_missed:
    movi    a3, 1
    or      a2, a2, a3
    s32i    a2, a0, 0
    memw
    s32i    a2, a0, 8
    l32i    a4, a0, 16
    addi    a4, a4, 1
    s32i    a4, a0, 16
    j       .Lauris_repair_end

    // Core 1. Stays as long as core 0 asks for it, or the timer has not been cleared.
.Lauris_level_4_core_1:
    l32r    a0, .Lauris_park
    s32i    a2, a0, 12
    s32i    a3, a0, 16
1:  memw
    l32i    a2, a0, 0           // what core 0 asks for
    memw
    l32i    a3, a0, 8           // up to where core 1 may go on
    beq     a2, a3, 2f
    memw
    s32i    a2, a0, 4           // the answer
    j       1b
2:  l32r    a0, .Lauris_repair
    memw
    l32i    a2, a0, 0
    memw
    l32i    a3, a0, 8
    beq     a2, a3, 4f
    memw
    s32i    a2, a0, 4
    bbci    a2, 0, 5f           // in stage 1, core 0 says when
    // Stage 3: core 0 has 7.5 us for itself.
    rsr.ccount a3
3:  rsr.ccount a2
    sub     a2, a2, a3
    addmi   a2, a2, -1792
    bltz    a2, 3b
    l32i    a2, a0, 0
    s32i    a2, a0, 8
    memw
5:  l32r    a0, .Lauris_park
    j       1b
4:  l32r    a0, .Lauris_park
    rsr.interrupt a2
    bbsi    a2, {repair_line}, 1b
    l32i    a2, a0, 12
    l32i    a3, a0, 16
    rsr.excsave4 a0
    rfi     4
    .size auris_level_4, . - auris_level_4
    ",
    stack_top = sym STACK_TOP,
    running = const RUNNING,
    masked = const crate::vectors::EXCEPTION | 15,
    rust = sym on_core_1,
    park = sym PARK,
    lines = const 1u32 << PARK_LINE | 1 << REPAIR_LINE,
    repair = sym REPAIR,
    repair_line = const REPAIR_LINE,
    timer = const REPAIR_TIMER,
    armed = const REPAIR_ARMED,
    period = const REPAIR_US,
    load = const REPAIR_LOAD,
    alarm = const REPAIR_ALARM_LOW,
    raw = const REPAIR_RAW,
    clear = const REPAIR_CLEAR,
);

/// Starts core 1 with `work`, on the `size` bytes at `stack`. Returns at once, and `chip::is_up` tells when it
/// runs.
///
/// # Safety
/// Once, in a thread. The stack must be a static that nothing else uses, and it and its size multiples of
/// [`STACK_ALIGN`].
pub unsafe fn start(stack: *mut u8, size: usize, work: fn() -> !) {
    unsafe extern "C" {
        fn auris_start_1();
    }
    STACK_BOTTOM.store(stack as usize, SeqCst);
    STACK_TOP.store(stack as usize + size, SeqCst);
    WORK.store(work as usize, SeqCst);
    // On core 0. Nothing raises the line before `release`.
    crate::interrupt::enable(1 << REPAIR_LINE);
    // SAFETY: promised by the caller, and the assembly above is in RAM.
    unsafe { chip::release(auris_start_1 as *const () as usize) };
}

/// `auris_fault` calls this instead of `auris_fault_report`, on a stack for each core, with all interrupts masked.
/// If both cores fail, only the first one gets to the report.
#[unsafe(no_mangle)]
extern "C" fn auris_fault_on_two_cores(fault: &fault::Fault) -> ! {
    chip::take_over();
    fault::auris_fault_report(fault)
}

extern "C" fn on_core_1() -> ! {
    // Each core has its own rules about addresses, guards and interrupts.
    crate::forbid_empty_addresses();
    // The ROM does this for core 0. Nobody has written down whether it does for core 1.
    // SAFETY: nothing is at the lowest 512 MiB.
    unsafe {
        asm!(
            "wdtlb {access}, {block}",
            "dsync",
            "witlb {access}, {block}",
            "isync",
            access = in(reg) crate::NO_ACCESS,
            block = in(reg) 0,
        )
    };
    // SAFETY: the stack ends there, and `start` was promised the alignment.
    unsafe { fault::guard(Guarded::MainStack, STACK_BOTTOM.load(SeqCst)) };
    chip::set_up();
    // SAFETY: `start` stores nothing but a `fn() -> !`.
    unsafe { core::mem::transmute::<usize, fn() -> !>(WORK.load(SeqCst))() }
}
