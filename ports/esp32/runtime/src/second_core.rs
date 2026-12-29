//! The first instructions of core 1, and the handler that parks it.
//!
//! Core 1 uses the vectors of core 0. Those for full and empty register windows work on any core, a fault
//! goes to a stack of its own in `vectors.rs`, and level 4 is only for the handler here. No other
//! interrupt is enabled on core 1.

use core::{
    arch::{asm, global_asm},
    sync::atomic::{AtomicUsize, Ordering::SeqCst},
};

use auris_chip_esp32::second_core::{self as chip, PARK, PARK_LINE};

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
    l32r    a2, .Lauris_start_1_state
    wsr.ps  a2
    rsync
    l32r    a2, .Lauris_start_1_rust
    callx4  a2
    .size auris_start_1, . - auris_start_1

    // Level 4 on core 1. The vector has put a0 in EXCSAVE4. Core 1 can be anywhere in its program, also in the
    // vector of a full window, so this uses no stack and no other register than those that it puts back.
    .section .rwtext.auris_park,\"ax\",@progbits
    .literal .Lauris_park, {park}
    .global auris_park
    .p2align 2
    .type auris_park,@function
auris_park:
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
2:  l32i    a2, a0, 12
    l32i    a3, a0, 16
    rsr.excsave4 a0
    rfi     4
    .size auris_park, . - auris_park
    ",
    stack_top = sym STACK_TOP,
    running = const RUNNING,
    masked = const crate::vectors::EXCEPTION | 15,
    rust = sym on_core_1,
    park = sym PARK,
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
    // SAFETY: `auris_park` serves this line, and a request that came before is served at once.
    unsafe { asm!("wsr.intenable {0}", "rsync", in(reg) 1u32 << PARK_LINE) };
    chip::set_up();
    // SAFETY: `start` stores nothing but a `fn() -> !`.
    unsafe { core::mem::transmute::<usize, fn() -> !>(WORK.load(SeqCst))() }
}
