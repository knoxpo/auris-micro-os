//! The first instructions of a program, and the vector table.
//!
//! The processor has 64 registers and shows 16 of them at a time. A call moves this window
//! on by 4, 8 or 12. When the window reaches registers that an older caller still uses, the
//! processor runs an "overflow" vector, which saves them on that caller's stack. When a
//! function returns to a caller whose registers were saved, an "underflow" vector brings
//! them back. Where they go on the stack is fixed by the Xtensa calling convention.
//!
//! Interrupts of level 1 to 3 go on in `interrupt.rs`. Every other vector ends in `auris_fault`,
//! which never returns.

// All assembly of a program is one file in the end, so names in here must not clash with others.
use core::arch::global_asm;

/// Bits of the processor state register.
pub const EXCEPTION: u32 = 1 << 4;
const USER_VECTORS: u32 = 1 << 5;
const WINDOWED: u32 = 1 << 18;
/// The state of ordinary code, with all interrupts allowed.
pub const RUNNING: u32 = WINDOWED | USER_VECTORS;

global_asm!(
    "
    // Forgets all callers: makes window 0 the only one in use. Every register is lost.
    // Exceptions and window checks must be off meanwhile, which the first write does.
    .macro auris_forget_windows
    movi    a2, {masked}
    wsr.ps  a2
    rsync
    movi    a2, 0
    wsr.lcount a2               // no hardware loop is running
    wsr.windowbase a2
    rsync
    movi    a2, 1
    wsr.windowstart a2
    rsync
    .endm

    .section .text.auris_start,\"ax\",@progbits
    .literal .Lauris_start_vectors, auris_vectors
    .literal .Lauris_start_stack, _stack_top
    .literal .Lauris_start_state, {running}
    .literal .Lauris_start_rust, auris_start
    .global _start
    .p2align 2
    .type _start,@function
_start:
    auris_forget_windows
    movi    a2, 0
    wsr.intenable a2            // no interrupt is enabled
    movi    a2, 1
    wsr.cpenable a2             // floating point is on
    l32r    a2, .Lauris_start_vectors
    wsr.vecbase a2
    l32r    a1, .Lauris_start_stack
    movi    a0, 0               // there is no caller
    l32r    a2, .Lauris_start_state
    wsr.ps  a2
    rsync
    l32r    a2, .Lauris_start_rust
    callx4  a2
    .size _start, . - _start

    // Loads the place of the fault record of this core. Core 1 has it at the top of the stack that its ROM
    // used. No program uses that memory.
    .macro auris_fault_place to
    .if     {second_core}
    rsr.prid \\to
    bbci    \\to, 13, .Lauris_core_0\\@
    l32r    \\to, .Lauris_fault_record_1
    j       .Lauris_placed\\@
    .endif
.Lauris_core_0\\@:
    l32r    \\to, .Lauris_fault_record
.Lauris_placed\\@:
    .endm

    // Reports the exception. Expects the kind in a0, the code address in EXCSAVE3 and the
    // a0 of the program in EXCSAVE1. The layout is that of `Fault`.
    .section .rwtext.auris_fault,\"ax\",@progbits
    .literal .Lauris_fault_record, _fault_stack_top - {fault_size}
    .if     {second_core}
    .literal .Lauris_fault_record_1, 0x3FFE7DC0 - {fault_size}
    .endif
    .literal .Lauris_fault_state, {running} + 5
    .if     {second_core}
    .literal .Lauris_fault_rust, auris_fault_on_two_cores
    .else
    .literal .Lauris_fault_rust, auris_fault_report
    .endif
    .literal .Lauris_cache_control, 0x3FF00040
    .global auris_fault
    .p2align 2
    .type auris_fault,@function
auris_fault:
    wsr.excsave2 a0
    auris_fault_place a0
    s32i    a1, a0, 4
    s32i    a2, a0, 8
    s32i    a3, a0, 12
    s32i    a4, a0, 16
    s32i    a5, a0, 20
    s32i    a6, a0, 24
    s32i    a7, a0, 28
    s32i    a8, a0, 32
    s32i    a9, a0, 36
    s32i    a10, a0, 40
    s32i    a11, a0, 44
    s32i    a12, a0, 48
    s32i    a13, a0, 52
    s32i    a14, a0, 56
    s32i    a15, a0, 60
    rsr.excsave1 a2
    s32i    a2, a0, 0
    rsr.excsave2 a2
    s32i    a2, a0, 64
    rsr.excsave3 a2
    s32i    a2, a0, 68
    rsr.epc1 a2
    s32i    a2, a0, 72
    rsr.exccause a2
    s32i    a2, a0, 76
    rsr.excvaddr a2
    s32i    a2, a0, 80
    // Flash access turns the cache off, and the report runs from flash. Core 1 stands still then, so
    // it has no fault with its cache off.
    .if     {second_core}
    rsr.prid a2
    bbsi    a2, 13, .Lauris_cache_is_on
    .endif
    l32r    a3, .Lauris_cache_control
    l32i    a2, a3, 0
    movi    a4, 8
    or      a2, a2, a4
    s32i    a2, a3, 0
    memw
    l32i    a2, a3, 0           // waits until the write has arrived
.Lauris_cache_is_on:
    auris_forget_windows
    auris_fault_place a1        // the stack grows down from the record
    movi    a0, 0
    l32r    a2, .Lauris_fault_state
    wsr.ps  a2
    rsync
    auris_fault_place a6        // the first argument of a function called with callx4
    l32r    a2, .Lauris_fault_rust
    callx4  a2
    .size auris_fault, . - auris_fault

    // A vector that only reports. `pc` is the register with the interrupted code address.
    .macro auris_report_vector pc, kind
    wsr.excsave1 a0
    rsr.\\pc a0
    wsr.excsave3 a0
    movi    a0, \\kind
    j       auris_fault
    .endm

    // The offsets are fixed by the processor. The assembler refuses a vector that does not fit.
    .section .vectors,\"ax\",@progbits
    .global auris_vectors
    .p2align 10
auris_vectors:
.Lauris_overflow4:
    s32e    a0, a5, -16
    s32e    a1, a5, -12
    s32e    a2, a5, -8
    s32e    a3, a5, -4
    rfwo

    .org 0x40
.Lauris_underflow4:
    l32e    a0, a5, -16
    l32e    a1, a5, -12
    l32e    a2, a5, -8
    l32e    a3, a5, -4
    rfwu
    // `movsp` moves the stack pointer, but the caller's registers were saved relative to the
    // old one. Loads them back, so that `movsp` can run again. This goes to the caller's
    // window and marks it as the old one, as if an underflow had happened there. It sits
    // here because it must reach the underflow vectors with short branches.
    .p2align 2
.Lauris_move_stack:
    rsr.windowbase a0
    rotw    -1                  // the caller's window. a0 is now a4
    rsr.ps  a2
    extui   a3, a2, 8, 4        // the old window that the state names
    xor     a3, a3, a4
    rsr.excsave1 a4             // the original a0
    slli    a3, a3, 8
    xor     a2, a2, a3
    wsr.ps  a2
    rsync
    bbci    a4, 31, .Lauris_underflow4  // bits 30 and 31 of a return address hold the call size
    rotw    -1
    bbci    a8, 30, .Lauris_underflow8
    rotw    -1
    j       .Lauris_underflow12

    .org 0x80
    s32e    a0, a9, -16
    l32e    a0, a1, -12
    s32e    a1, a9, -12
    s32e    a2, a9, -8
    s32e    a3, a9, -4
    s32e    a4, a0, -32
    s32e    a5, a0, -28
    s32e    a6, a0, -24
    s32e    a7, a0, -20
    rfwo

    .org 0xC0
.Lauris_underflow8:
    l32e    a0, a9, -16
    l32e    a1, a9, -12
    l32e    a2, a9, -8
    l32e    a7, a1, -12
    l32e    a3, a9, -4
    l32e    a4, a7, -32
    l32e    a5, a7, -28
    l32e    a6, a7, -24
    l32e    a7, a7, -20
    rfwu

    .org 0x100
    s32e    a0, a13, -16
    l32e    a0, a1, -12
    s32e    a1, a13, -12
    s32e    a2, a13, -8
    s32e    a3, a13, -4
    s32e    a4, a0, -48
    s32e    a5, a0, -44
    s32e    a6, a0, -40
    s32e    a7, a0, -36
    s32e    a8, a0, -32
    s32e    a9, a0, -28
    s32e    a10, a0, -24
    s32e    a11, a0, -20
    rfwo

    .org 0x140
.Lauris_underflow12:
    l32e    a0, a13, -16
    l32e    a1, a13, -12
    l32e    a2, a13, -8
    l32e    a11, a1, -12
    l32e    a3, a13, -4
    l32e    a4, a11, -48
    l32e    a5, a11, -44
    l32e    a6, a11, -40
    l32e    a7, a11, -36
    l32e    a8, a11, -32
    l32e    a9, a11, -28
    l32e    a10, a11, -24
    l32e    a11, a11, -20
    rfwu

    .org 0x180
    wsr.excsave2 a0
    j       auris_interrupt_2
    .org 0x1C0
    wsr.excsave3 a0
    j       auris_interrupt_3
    .org 0x200
    .if     {second_core}       // only core 1 has an interrupt of this level
    wsr.excsave4 a0
    j       auris_park
    .else
    auris_report_vector epc4, 4
    .endif
    .org 0x240
    auris_report_vector epc5, 5
    .org 0x280                  // debug
    auris_report_vector epc6, 6
    .org 0x2C0                  // cannot be masked
    auris_report_vector epc7, 7
    .org 0x300                  // exceptions while PS.UM is 0, which this package never uses
    auris_report_vector epc1, 1
    .org 0x340                  // exceptions, and interrupts of level 1
    wsr.excsave1 a0
    rsr.exccause a0
    beqi    a0, 5, 1f
    beqi    a0, 4, 2f
    rsr.epc1 a0
    wsr.excsave3 a0
    movi    a0, 1
    j       auris_fault
1:  j       .Lauris_move_stack
2:  j       auris_interrupt_1
    .org 0x3C0                  // an exception inside a vector
    auris_report_vector depc, {double}
    .org 0x400
    ",
    masked = const EXCEPTION | 15,
    running = const RUNNING,
    fault_size = const size_of::<crate::fault::Fault>(),
    double = const crate::fault::DOUBLE,
    second_core = const cfg!(feature = "second-core") as u32,
);
