//! Fills the registers, lets another thread run, and looks whether they came back.

use core::arch::global_asm;

use auris_chip_esp32::reset;

global_asm!(
    "
    .macro must_be register, value, kind
    beq\\kind \\register, \\value, 9f
    j       .Lbad
9:
    .endm

    .section .text.check_registers, \"ax\"
    .global check_registers
    .p2align 2
    .type check_registers, @function
// check_registers(pattern: u32, rounds: u32, double: u32) -> u32
// Returns the rounds that are left: 0 if every register always came back. Looks at the registers for
// double precision only if `double` is not 0.
// Each round switches three times, inside a hardware loop.
// Two threads that take turns here have the same values in a0, a13, a14, a15, lbeg, lend and lcount.
// So only the mixed switches notice if one of them gets such a register from the other.
check_registers:
    entry   a1, 64
    s32i    a2, a1, 16
    s32i    a3, a1, 20
    s32i    a4, a1, 24
.Lround:
    l32i    a2, a1, 16
    .irp    n, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15
    addi    a3, a2, 40 + \\n
    wfr     f\\n, a3
    .endr
    .irp    name, scompare1, acclo, acchi, m0, m1, m2, m3
    wsr.\\name a2
    .endr
    .irp    name, f64r_lo, f64r_hi, f64s
    wur.\\name a2
    .endr
    extui   a3, a2, 0, 5
    slli    a3, a3, 7
    wur.fsr a3
    extui   a3, a2, 0, 16
    wsr.br  a3
    extui   a3, a2, 0, 2
    wur.fcr a3
    wur.threadptr a2
    extui   a3, a2, 0, 5
    wsr.sar a3
    movi    a14, 0
    addi    a3, a2, 3
    addi    a4, a2, 4
    addi    a5, a2, 5
    addi    a6, a2, 6
    addi    a7, a2, 7
    addi    a8, a2, 8
    addi    a9, a2, 9
    addi    a10, a2, 10
    addi    a11, a2, 11
    addi    a12, a2, 12
    movi    a13, 3
    movi    a15, 1
    slli    a15, a15, 29
    // `slli` does not touch SAR.
    loop    a13, .Lloop_end
    wsr.intset a15
    rsync
    nop
    nop
    addi    a14, a14, 1
.Lloop_end:
    must_be a14, 3, i
    must_be a13, 3, i
    addi    a3, a3, -3
    must_be a3, a2
    addi    a4, a4, -4
    must_be a4, a2
    addi    a5, a5, -5
    must_be a5, a2
    addi    a6, a6, -6
    must_be a6, a2
    addi    a7, a7, -7
    must_be a7, a2
    addi    a8, a8, -8
    must_be a8, a2
    addi    a9, a9, -9
    must_be a9, a2
    addi    a10, a10, -10
    must_be a10, a2
    addi    a11, a11, -11
    must_be a11, a2
    addi    a12, a12, -12
    must_be a12, a2
    extui   a15, a15, 29, 3
    must_be a15, 1, i
    rsr.sar a4
    extui   a3, a2, 0, 5
    must_be a3, a4
    .irp    n, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15
    rfr     a3, f\\n
    addi    a3, a3, -40 - \\n
    must_be a3, a2
    .endr
    .irp    name, scompare1, acclo, m0, m1, m2, m3
    rsr.\\name a3
    must_be a3, a2
    .endr
    rsr.acchi a3
    extui   a3, a3, 0, 8
    extui   a4, a2, 0, 8
    must_be a3, a4
    l32i    a4, a1, 24
    beqz    a4, .Lno_double
    .irp    name, f64r_lo, f64r_hi, f64s
    rur.\\name a3
    must_be a3, a2
    .endr
.Lno_double:
    rur.fsr a3
    extui   a4, a2, 0, 5
    slli    a4, a4, 7
    must_be a3, a4
    rsr.br  a3
    extui   a4, a2, 0, 16
    must_be a3, a4
    rur.fcr a3
    extui   a4, a2, 0, 2
    must_be a3, a4
    movi    a4, 0
    wur.fcr a4
    rur.threadptr a3
    must_be a3, a2
    l32i    a3, a1, 16
    must_be a3, a2
    l32i    a3, a1, 20
    addi    a3, a3, -1
    s32i    a3, a1, 20
    bnez    a3, .Lround
.Lbad:
    l32i    a2, a1, 20
    retw
    .size check_registers, . - check_registers

    .macro differs from, n      // counts in a9 if a8 is not that register plus n
    addi    a10, \\from, \\n
    beq     a8, a10, 9f
    addi    a9, a9, 1
9:
    .endm

    .global check_call
    .p2align 2
    .type check_call, @function
// check_call(pattern: u32, f: extern fn()) -> u32
// Calls f, and returns how many registers have changed that a call must keep. Leaves other values
// in those that it need not keep, so that a thread that gets them by mistake notices.
check_call:
    entry   a1, 48
    rur.fcr a4
    s32i    a4, a1, 0
    rur.threadptr a4
    s32i    a4, a1, 4
    .irp    n, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15
    wfr     f\\n, a2
    .endr
    .irp    name, scompare1, acclo, m0, m1, m2, m3
    wsr.\\name a2
    .endr
    extui   a4, a2, 0, 16
    wsr.br  a4
    addi    a4, a2, 1
    wur.threadptr a4
    extui   a4, a2, 4, 2        // the rounding mode
    wur.fcr a4
    extui   a5, a2, 8, 5        // the results of earlier calculations
    slli    a5, a5, 7
    wur.fsr a5
    addi    a4, a2, 4
    addi    a5, a2, 5
    addi    a6, a2, 6
    addi    a7, a2, 7
    s32i    a2, a1, 8
    callx8  a3
    movi    a9, 0
    l32i    a8, a1, 8
    differs a2, 0
    mov     a8, a4
    differs a2, 4
    mov     a8, a5
    differs a2, 5
    mov     a8, a6
    differs a2, 6
    mov     a8, a7
    differs a2, 7
    rur.threadptr a8
    differs a2, 1
    rur.fcr a8
    extui   a4, a2, 4, 2
    differs a4, 0
    rur.fsr a8
    extui   a4, a2, 8, 5
    slli    a4, a4, 7
    differs a4, 0
    l32i    a4, a1, 0
    wur.fcr a4
    l32i    a4, a1, 4
    wur.threadptr a4
    mov     a2, a9
    retw
    .size check_call, . - check_call
    "
);

/// Returns the rounds that are left: 0 if every register always came back.
///
/// # Safety
/// Only sound while software interrupt 1 is enabled and makes the thread give way.
pub unsafe fn check_registers(pattern: u32, rounds: u32) -> u32 {
    unsafe extern "C" {
        fn check_registers(pattern: u32, rounds: u32, double: u32) -> u32;
    }
    // The emulator does not have the three registers for double precision.
    let double = !reset::emulated();
    // SAFETY: promised by the caller.
    unsafe { check_registers(pattern, rounds, u32::from(double)) }
}

unsafe extern "C" {
    pub safe fn check_call(pattern: u32, f: extern "C" fn()) -> u32;
}
