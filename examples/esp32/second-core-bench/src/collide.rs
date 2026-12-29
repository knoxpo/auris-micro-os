//! Tries to raise fault 3.15 of the chip: three of the four paths from the cores to their caches miss in the same
//! set at the same moment.
//!
//! Each cache has 32 KiB in two ways and lines of 32 bytes, so addresses 16 KiB apart fall into the same set. A round
//! goes through four lines of code and four of constants, all in one set. A set holds two, so nearly all of them miss,
//! round after round. The load of each line is still on its way when the next line of code is needed: in one half of the
//! ways behind a jump, and in the other half behind the end of the line, where the processor fetches ahead. So each core
//! should have a miss for code and one for data at the same time. No register shows whether three of them ever met.

use core::arch::global_asm;

/// Which set, times the size of a line.
const SET: usize = 100 * 32;
/// The set where code without jumps begins. It loads from the next set, which is that of its next line.
const AHEAD: usize = 200 * 32;
const WAY: usize = 0x4000;

/// Two times four lines of constants.
#[repr(C, align(16384))]
struct Constants([u32; 2 * WAY]);
static CONSTANTS: Constants = {
    let mut words = [1; 2 * WAY];
    let mut n = 1;
    while n < words.len() {
        words[n] = next(words[n - 1]);
        n += 1;
    }
    Constants(words)
};
const fn next(word: u32) -> u32 {
    word.wrapping_mul(0x0101_4A35).wrapping_add(0x9E37_79B9)
}

/// What [`sum`] has to give, calculated by the compiler from the rule and not from the constants.
pub const SUM: u32 = {
    let (mut sum, mut word, mut n) = (0u32, 1, 0);
    while n < 2 * WAY {
        sum = sum.rotate_left(1).wrapping_add(word);
        word = next(word);
        n += 1;
    }
    sum
};
/// Adds up all the constants, which are four times as many as the cache can hold.
pub fn sum() -> u32 {
    let words = core::hint::black_box(&CONSTANTS).0.iter();
    words.fold(0u32, |sum, &word| sum.rotate_left(1).wrapping_add(word))
}

global_asm!(
    "
    .section .text.collide_lines,\"ax\",@progbits
    .p2align 14
    .global collide_lines
collide_lines:
    .org    0 * {way} + {set}
collide_0:
    l32i    a14, a2, 0
    j       collide_1
    .org    0 * {way} + {ahead}
ahead_0:
    nop.n
    .rept   9
    nop
    .endr
    l32i    a14, a2, 0
    .rept   0
    nop
    .endr
    j       ahead_1
    .org    1 * {way} + {set}
collide_1:
    l32i    a14, a8, 0
    j       collide_2
    .org    1 * {way} + {ahead}
ahead_1:
    nop.n
    .rept   8
    nop
    .endr
    l32i    a14, a8, 0
    .rept   1
    nop
    .endr
    j       ahead_2
    .org    2 * {way} + {set}
collide_2:
    l32i    a14, a9, 0
    j       collide_3
    .org    2 * {way} + {ahead}
ahead_2:
    nop.n
    .rept   7
    nop
    .endr
    l32i    a14, a9, 0
    .rept   2
    nop
    .endr
    j       ahead_3
    .org    3 * {way} + {set}
collide_3:
    l32i    a14, a10, 0
    jx      a7
    .org    3 * {way} + {ahead}
ahead_3:
    nop.n
    .rept   6
    nop
    .endr
    l32i    a14, a10, 0
    .rept   3
    nop
    .endr
    jx      a7
    .org    4 * {way} + {set}
collide_4:
    l32i    a14, a2, 0
    j       collide_5
    .org    4 * {way} + {ahead}
ahead_4:
    nop.n
    .rept   9
    nop
    .endr
    l32i    a14, a2, 0
    .rept   0
    nop
    .endr
    j       ahead_5
    .org    5 * {way} + {set}
collide_5:
    l32i    a14, a8, 0
    j       collide_6
    .org    5 * {way} + {ahead}
ahead_5:
    nop.n
    .rept   8
    nop
    .endr
    l32i    a14, a8, 0
    .rept   1
    nop
    .endr
    j       ahead_6
    .org    6 * {way} + {set}
collide_6:
    l32i    a14, a9, 0
    j       collide_7
    .org    6 * {way} + {ahead}
ahead_6:
    nop.n
    .rept   7
    nop
    .endr
    l32i    a14, a9, 0
    .rept   2
    nop
    .endr
    j       ahead_7
    .org    7 * {way} + {set}
collide_7:
    l32i    a14, a10, 0
    jx      a7
    .org    7 * {way} + {ahead}
ahead_7:
    nop.n
    .rept   6
    nop
    .endr
    l32i    a14, a10, 0
    .rept   3
    nop
    .endr
    jx      a7

    // a2: constants, a3: rounds, a4: first line of code, a5: 0, or where the waits between rounds begin.
    // Returns the cycles of the longest round. In RAM, so that only the lines above go through the cache.
    .section .rwtext.collide_rounds,\"ax\",@progbits
    .literal .Lcollide_back, 2f
    .literal .Lcollide_way, {way}
    .global collide_rounds
    .p2align 2
    .type collide_rounds,@function
collide_rounds:
    entry   a1, 32
    l32r    a14, .Lcollide_way
    add     a8, a2, a14
    add     a9, a8, a14
    add     a10, a9, a14
    l32r    a7, .Lcollide_back
    movi    a11, 0
    rsr.ccount a12
1:  jx      a4
    .p2align 2
2:  rsr.ccount a13
    sub     a14, a13, a12
    maxu    a11, a11, a14
    mov     a12, a13
    beqz    a5, 4f
    slli    a14, a5, 13
    xor     a5, a5, a14
    srli    a14, a5, 15
    srli    a14, a14, 2
    xor     a5, a5, a14
    slli    a14, a5, 5
    xor     a5, a5, a14
    extui   a14, a5, 0, 9
3:  addi    a14, a14, -1
    bgez    a14, 3b
4:  addi    a3, a3, -1
    bnez    a3, 1b
    mov     a2, a11
    retw
    .size collide_rounds, . - collide_rounds
    ",
    way = const WAY,
    set = const SET,
    ahead = const AHEAD,
);

/// Which lines the two cores take, and whether they wait between rounds, each time for another number of cycles.
#[derive(Clone, Copy)]
pub struct Way {
    pub name: &'static str,
    pub same_lines: bool,
    pub ahead: bool,
    pub waits: bool,
}
pub static WAYS: [Way; 6] = [
    Way {
        name: "behind a jump, the same lines",
        same_lines: true,
        ahead: false,
        waits: false,
    },
    Way {
        name: "behind a jump, other lines",
        same_lines: false,
        ahead: false,
        waits: false,
    },
    Way {
        name: "behind a jump, other lines, with waits",
        same_lines: false,
        ahead: false,
        waits: true,
    },
    Way {
        name: "fetched ahead, the same lines",
        same_lines: true,
        ahead: true,
        waits: false,
    },
    Way {
        name: "fetched ahead, other lines",
        same_lines: false,
        ahead: true,
        waits: false,
    },
    Way {
        name: "fetched ahead, other lines, with waits",
        same_lines: false,
        ahead: true,
        waits: true,
    },
];

/// Runs this many rounds on this core. Returns the cycles of the longest one.
pub fn rounds(core: usize, way: &Way, count: u32, seed: u32) -> u32 {
    unsafe extern "C" {
        static collide_lines: u8;
        fn collide_rounds(constants: usize, rounds: u32, code: usize, seed: u32) -> u32;
    }
    let half = if way.same_lines { 0 } else { core * 4 * WAY };
    let [code, constants] = if way.ahead {
        [AHEAD, AHEAD + 32]
    } else {
        [SET, SET]
    };
    let seed = if way.waits { seed | 1 } else { 0 };
    // SAFETY: the function only reads the constants and runs the lines above.
    unsafe {
        collide_rounds(
            &raw const CONSTANTS as usize + half + constants,
            count,
            &raw const collide_lines as usize + half + code,
            seed,
        )
    }
}
