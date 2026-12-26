//! Fills the registers, lets another thread run, and looks whether they came back.

use core::arch::global_asm;

global_asm!(
    "
    .section .text.check_registers, \"ax\"
    .global check_registers
    .p2align 2
    .type check_registers, @function
// check_registers(pattern: u32, rounds: u32) -> u32
// Returns the rounds that are left: 0 if every register always came back.
// Each round switches three times, inside a hardware loop.
check_registers:
    entry   a1, 64
    s32i    a2, a1, 16
    s32i    a3, a1, 20
.Lround:
    l32i    a2, a1, 16
    wfr     f0, a2
    addi    a3, a2, 40
    wfr     f7, a3
    addi    a3, a2, 41
    wfr     f15, a3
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
    bnei    a14, 3, .Lbad
    bnei    a13, 3, .Lbad
    addi    a3, a3, -3
    bne     a3, a2, .Lbad
    addi    a4, a4, -4
    bne     a4, a2, .Lbad
    addi    a5, a5, -5
    bne     a5, a2, .Lbad
    addi    a6, a6, -6
    bne     a6, a2, .Lbad
    addi    a7, a7, -7
    bne     a7, a2, .Lbad
    addi    a8, a8, -8
    bne     a8, a2, .Lbad
    addi    a9, a9, -9
    bne     a9, a2, .Lbad
    addi    a10, a10, -10
    bne     a10, a2, .Lbad
    addi    a11, a11, -11
    bne     a11, a2, .Lbad
    addi    a12, a12, -12
    bne     a12, a2, .Lbad
    extui   a15, a15, 29, 3
    bnei    a15, 1, .Lbad
    rsr.sar a4
    extui   a3, a2, 0, 5
    bne     a3, a4, .Lbad
    rfr     a3, f0
    bne     a3, a2, .Lbad
    rfr     a3, f7
    addi    a3, a3, -40
    bne     a3, a2, .Lbad
    rfr     a3, f15
    addi    a3, a3, -41
    bne     a3, a2, .Lbad
    l32i    a3, a1, 16
    bne     a3, a2, .Lbad
    l32i    a3, a1, 20
    addi    a3, a3, -1
    s32i    a3, a1, 20
    bnez    a3, .Lround
.Lbad:
    l32i    a2, a1, 20
    retw
    .size check_registers, . - check_registers
    "
);

unsafe extern "C" {
    /// Only sound while software interrupt 1 is enabled and makes the thread give way.
    pub fn check_registers(pattern: u32, rounds: u32) -> u32;
}
