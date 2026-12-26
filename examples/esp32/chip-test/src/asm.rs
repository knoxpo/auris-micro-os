//! Functions that need full control of the registers.

use core::arch::global_asm;

unsafe extern "C" {
    /// Fills every register with values made from `seed`, waits in a hardware loop, and counts
    /// the registers that have changed, as often as `rounds` says.
    pub fn check_registers(seed: u32, rounds: u32) -> u32;
    /// Ruins everything that a handler may change without putting it back.
    pub fn clobber();
}

global_asm!(
    "
    // A register whose value is the seed plus a number, cut to its width.
    .macro value to, n, width
    addi    \\to, a2, \\n
    .if \\width < 32
    extui   \\to, \\to, 0, \\width
    .endif
    .endm
    .macro same                 // counts in a3 if a4 and a5 differ
    beq     a4, a5, 9f
    addi    a3, a3, 1
9:
    .endm
    .macro each_special do      // sar's sixth bit only means something to other instructions
    \\do    wsr, rsr, sar, 1, 5
    \\do    wsr, rsr, br, 2, 16
    \\do    wsr, rsr, scompare1, 3, 32
    \\do    wsr, rsr, acclo, 4, 32
    \\do    wsr, rsr, acchi, 5, 7
    \\do    wsr, rsr, m0, 6, 32
    \\do    wsr, rsr, m1, 7, 32
    \\do    wsr, rsr, m2, 8, 32
    \\do    wsr, rsr, m3, 9, 32
    \\do    wur, rur, threadptr, 10, 32
    \\do    wur, rur, f64r_lo, 11, 32
    \\do    wur, rur, f64r_hi, 12, 32
    .endm
    .macro set_special write, read, name, n, width
    value   a4, \\n, \\width
    \\write\\().\\name a4
    .endm
    .macro check_special write, read, name, n, width
    \\read\\().\\name a4
    value   a5, \\n, \\width
    same
    .endm

    .section .text.check_registers,\"ax\",@progbits
    .global check_registers
    .p2align 2
    .type check_registers,@function
check_registers:
    entry   a1, 48
    s32i    a3, a1, 0
    movi    a3, 0
1:  each_special set_special
    .irp    n, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15
    addi    a4, a2, 20 + \\n
    wfr     f\\n, a4
    .endr
    .irp    n, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15
    addi    a\\n, a2, 40 + \\n
    .endr
    rsync
    movi    a4, 0
    movi    a5, 1000
    loop    a5, 2f
    addi    a4, a4, 1
    nop
2:  movi    a5, 1000
    same
    .irp    n, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15
    addi    a4, a2, 40 + \\n
    mov     a5, a\\n
    same
    .endr
    .irp    n, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15
    rfr     a4, f\\n
    addi    a5, a2, 20 + \\n
    same
    .endr
    each_special check_special
    addi    a2, a2, 77
    l32i    a4, a1, 0
    addi    a4, a4, -1
    s32i    a4, a1, 0
    beqz    a4, 3f
    j       1b
3:  mov     a2, a3
    retw
    .size check_registers, . - check_registers

    .section .rwtext.chip_test.clobber,\"ax\",@progbits
    .global clobber
    .p2align 2
    .type clobber,@function
clobber:
    entry   a1, 32
    movi    a2, -86
    .irp    n, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15
    mov     a\\n, a2
    .endr
    .irp    name, scompare1, acclo, acchi, br
    wsr.\\name a2
    .endr
    movi    a3, 21
    wsr.sar a3
    loop    a3, 1f
    nop
1:  retw
    .size clobber, . - clobber
    "
);
