//! What Rust code never does by itself: calls of every window size, and crashes at a known
//! instruction.

use core::arch::global_asm;

unsafe extern "C" {
    /// Each calls itself `n` times and adds up registers that must survive the calls: one,
    /// two or three per call.
    pub fn calls_of_4(n: u32) -> u32;
    pub fn calls_of_8(n: u32) -> u32;
    pub fn calls_of_12(n: u32) -> u32;
    /// Each calls a function that moves its stack pointer while its caller's registers are on
    /// the stack. Returns 7 plus one, two or three times `n`.
    pub fn moves_stack_4(n: u32) -> u32;
    pub fn moves_stack_8(n: u32) -> u32;
    pub fn moves_stack_12(n: u32) -> u32;

    pub fn read_empty();
    pub fn read_empty_at();
    pub fn read_nowhere();
    pub fn read_nowhere_at();
    pub fn write_empty();
    pub fn write_empty_at();
    pub fn illegal();
    pub fn illegal_at();
    pub fn divide();
    pub fn divide_at();
    pub fn read_byte();
    pub fn read_byte_at();
    pub fn jump_to_data();
    pub fn interrupt_1();
    pub fn interrupt_3();
    pub fn break_here();
    pub fn break_here_at();
    pub fn write_watched();
    pub fn write_watched_at();
    pub fn ruin_stack();
}

global_asm!(
    "
    .macro function name
    .global \\name
    .p2align 2
    .type \\name,@function
\\name:
    .endm

    .section .text.start_test,\"ax\",@progbits
    .literal in_instruction_ram, 0x40080001
    .literal nowhere, 0x80000010
    .literal in_data_ram, 0x3FFC0000
    .literal software_interrupt_3, 1 << 29
    .literal in_upper_ram, 0x3FFE7E30
    .literal watch_writes_of_a_word, 0x8000003C

function calls_of_4
    entry   a1, 64
    mov     a3, a2
    beqz    a2, 1f
    addi    a6, a2, -1
    call4   calls_of_4
    add     a2, a3, a6
1:  retw

function calls_of_8
    entry   a1, 64
    mov     a3, a2
    mov     a7, a2
    beqz    a2, 1f
    addi    a10, a2, -1
    call8   calls_of_8
    add     a2, a3, a10
    add     a2, a2, a7
1:  retw

function calls_of_12
    entry   a1, 64
    mov     a3, a2
    mov     a7, a2
    mov     a11, a2
    beqz    a2, 1f
    addi    a14, a2, -1
    call12  calls_of_12
    add     a2, a3, a14
    add     a2, a2, a7
    add     a2, a2, a11
1:  retw

function move_stack
    entry   a1, 64
    movi    a10, 20
    call8   calls_of_8          // now the caller's registers are on the stack
    addi    a3, a1, -64
    movsp   a1, a3
    movi    a10, 20
    call8   calls_of_8
    movi    a2, 7
    retw

function moves_stack_4
    entry   a1, 64
    mov     a3, a2
    call4   move_stack
    add     a2, a3, a6
    retw

function moves_stack_8
    entry   a1, 64
    mov     a3, a2
    mov     a7, a2
    call8   move_stack
    add     a2, a3, a10
    add     a2, a2, a7
    retw

function moves_stack_12
    entry   a1, 64
    mov     a3, a2
    mov     a7, a2
    mov     a11, a2
    call12  move_stack
    add     a2, a3, a14
    add     a2, a2, a7
    add     a2, a2, a11
    retw

function read_empty
    entry   a1, 32
    movi    a2, 16
    .global read_empty_at
read_empty_at:
    l32i    a2, a2, 0
    retw

function read_nowhere
    entry   a1, 32
    l32r    a2, nowhere
    .global read_nowhere_at
read_nowhere_at:
    l32i    a2, a2, 0
    retw

function write_empty
    entry   a1, 32
    movi    a2, 16
    .global write_empty_at
write_empty_at:
    s32i    a2, a2, 0
    retw

function illegal
    entry   a1, 32
    .global illegal_at
illegal_at:
    ill
    retw

function divide
    entry   a1, 32
    movi    a2, 1
    movi    a3, 0
    .global divide_at
divide_at:
    quos    a2, a2, a3
    retw

function read_byte
    entry   a1, 32
    l32r    a2, in_instruction_ram
    .global read_byte_at
read_byte_at:
    l8ui    a2, a2, 0
    retw

function jump_to_data
    entry   a1, 32
    l32r    a2, in_data_ram
    callx8  a2
    retw

    // Lets the processor's own software interrupts in, then raises one.
function interrupt_1
    entry   a1, 32
    movi    a2, 1 << 7
    j       raise
function interrupt_3
    entry   a1, 32
    l32r    a2, software_interrupt_3
raise:
    rsil    a3, 0
    wsr.intenable a2
    wsr.intset a2
    rsync
    nop
    nop
    retw

function break_here
    entry   a1, 32
    .global break_here_at
break_here_at:
    break   1, 15
    retw

    // Nothing else uses this word of the upper data RAM.
function write_watched
    entry   a1, 32
    l32r    a2, in_upper_ram
    wsr.dbreaka0 a2
    l32r    a3, watch_writes_of_a_word
    wsr.dbreakc0 a3
    dsync
    .global write_watched_at
write_watched_at:
    s32i    a3, a2, 0
    retw

    // The next overflow saves registers through this stack pointer.
function ruin_stack
    entry   a1, 32
    movi    a1, 256
    movi    a10, 20
    call8   calls_of_8
    retw
    "
);
