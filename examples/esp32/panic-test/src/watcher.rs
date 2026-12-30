//! A program for the coprocessor of the chip (ULP). It belongs to the low-power part, which a restart by
//! software leaves alone. So it goes on while the processor restarts, and sees what the pins do then.
//!
//! It looks at the pins again and again, and notes each change with the number of the look.
//!
//! Source: ESP32 Technical Reference Manual 5.9, the chapter about the ULP coprocessor.

use auris_chip_esp32::{pin::Pin, reg, timer};

/// Where the coprocessor finds its program and leaves its notes: the slow low-power memory.
const MEMORY: usize = 0x5000_0000;
/// Notes that fit. Each has a word for the look and one for the pins.
pub const NOTES: usize = 600;

#[repr(C)]
struct Shared {
    program: [u32; 32],
    notes: [[u32; 2]; NOTES],
}
#[unsafe(link_section = ".rtc_slow.panic_test")]
static mut SHARED: Shared = Shared {
    program: [0; 32],
    notes: [[0; 2]; NOTES],
};

const START: usize = 0x3FF4_882C;
const FORCE: u32 = 1 << 8;
const GO: u32 = 1 << 9;
/// The first bit that the coprocessor looks at: that of GPIO25.
const FIRST: u32 = 20;

/// The bit of this pin in a note.
pub fn bit(pin: Pin) -> u32 {
    const PINS: [u8; 12] = [25, 26, 33, 32, 4, 0, 2, 15, 13, 12, 14, 27];
    let place = PINS.iter().position(|&number| number == pin.number());
    1 << place.expect("the coprocessor cannot see this pin")
}

// The four registers of the coprocessor.
const R0: u32 = 0;
const LAST: u32 = 1;
const PLACE: u32 = 2;
const LOOK: u32 = 3;

const HALT: u32 = 11 << 28;
/// `to = from + number`.
const fn add(to: u32, from: u32, number: u32) -> u32 {
    7 << 28 | 1 << 25 | (number & 0xFFFF) << 4 | from << 2 | to
}
const fn and(to: u32, from: u32, number: u32) -> u32 {
    add(to, from, number) | 2 << 21
}
const fn set(to: u32, number: u32) -> u32 {
    add(to, 0, number) | 4 << 21
}
/// `to = one - other`, for registers.
const fn subtract(to: u32, one: u32, other: u32) -> u32 {
    7 << 28 | 1 << 21 | other << 4 | one << 2 | to
}
const fn copy(to: u32, from: u32) -> u32 {
    7 << 28 | 4 << 21 | from << 2 | to
}
/// Stores the lower half of a register at the word `PLACE + offset`.
const fn store(from: u32, offset: u32) -> u32 {
    6 << 28 | 4 << 25 | offset << 10 | PLACE << 2 | from
}
/// `R0` = 12 levels, from [`FIRST`] on. The register is `RTC_GPIO_IN`.
const LOOK_AT_PINS: u32 = 2 << 28 | (FIRST + 11) << 23 | FIRST << 18 | 1 << 8 | 0x24 / 4;
/// Goes on at this word, always or if the last calculation was 0 or ran over.
const fn jump(to: u32, when: u32) -> u32 {
    8 << 28 | when << 22 | to << 2
}
const ALWAYS: u32 = 0;
const IF_ZERO: u32 = 1;
const IF_OVER: u32 = 2;
/// Goes on so many words further if `R0` is at least `number`.
const fn skip_from(number: u32, words: u32) -> u32 {
    8 << 28 | 1 << 25 | words << 17 | 1 << 16 | number
}

const AGAIN: usize = 3;

/// Looks at these pins from now on, and forgets all notes.
pub fn start(pins: u32) {
    stop();
    // SAFETY: only `start`, `stop` and `notes` use these, and the coprocessor stands still.
    unsafe {
        (&raw mut SHARED.notes).write_bytes(0, 1);
        let word = |address: usize| ((address - MEMORY) / 4) as u32;
        let at = word(&raw const SHARED.program as usize);
        let first = word(&raw const SHARED.notes as usize);
        let program = [
            set(PLACE, first),
            set(LOOK, 0),
            set(LAST, 0xFFFF),
            // `AGAIN`. If the number runs over, that is a note too.
            add(LOOK, LOOK, 1),
            jump(at + 10, IF_OVER),
            LOOK_AT_PINS,
            and(R0, R0, pins),
            subtract(LAST, LAST, R0),
            jump(at + 16, IF_ZERO),
            copy(LAST, R0),
            // A note.
            store(LOOK, 0),
            store(LAST, 1),
            add(PLACE, PLACE, 2),
            copy(R0, PLACE),
            skip_from(first + 2 * NOTES as u32, 4),
            jump(at + AGAIN as u32, ALWAYS),
            // Nothing new.
            copy(LAST, R0),
            jump(at + AGAIN as u32, ALWAYS),
            HALT,
        ];
        for (n, instruction) in program.into_iter().enumerate() {
            (&raw mut SHARED.program[n]).write_volatile(instruction);
        }
        let others = reg::read(START) & !(GO | FORCE | 0x7FF << 11);
        reg::write(START, others | at << 11);
        reg::write(START, others | at << 11 | FORCE);
        reg::write(START, others | at << 11 | FORCE | GO);
    }
}

/// The coprocessor stands still after this, and its notes stay.
pub fn stop() {
    // SAFETY: as in `start`. It comes to this instruction within some microseconds.
    unsafe { (&raw mut SHARED.program[AGAIN]).write_volatile(HALT) };
    let end = timer::now() + 100;
    while timer::now() < end {}
}

/// The number of the look and the levels, for each change since the start.
pub fn notes() -> impl Iterator<Item = (u32, u32)> {
    let mut high = 0;
    (0..NOTES)
        .map(|n| {
            // SAFETY: only read, after `stop`.
            let [look, levels] = unsafe { (&raw const SHARED.notes[n]).read_volatile() };
            // The upper halves hold what the coprocessor adds by itself.
            (look != 0 || levels != 0).then_some((look & 0xFFFF, levels & 0xFFFF))
        })
        .map_while(|note| note)
        .map(move |(look, levels)| {
            if look == 0 {
                high += 1 << 16;
            }
            (high + look, levels)
        })
}
