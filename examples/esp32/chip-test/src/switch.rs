//! Interrupts and thread switches must not change a register of the code they stop.

use core::{
    hint::black_box,
    ptr::null_mut,
    sync::atomic::{AtomicPtr, AtomicU32, AtomicUsize, Ordering::Relaxed},
};

use auris_chip_esp32::cpu;
use auris_runtime_esp32::{
    interrupt::{self, Frame, first_frame},
    println,
};

use crate::{asm, check, tick, wait_us};

const STACK_SIZE: usize = 4096;
#[repr(align(16))]
struct Stack {
    _bytes: [u8; STACK_SIZE],
}
static mut STACKS: [Stack; 2] = [const {
    Stack {
        _bytes: [0; STACK_SIZE],
    }
}; 2];

/// The frames of the threads, with `main` as the first.
static FRAMES: [AtomicPtr<Frame>; 3] = [const { AtomicPtr::new(null_mut()) }; 3];
static CURRENT: AtomicUsize = AtomicUsize::new(0);
/// How many of them take turns. The others wait.
static THREADS: AtomicUsize = AtomicUsize::new(3);
static SWITCHES: AtomicU32 = AtomicU32::new(0);
static ROUNDS: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
static WRONG: AtomicU32 = AtomicU32::new(0);

unsafe extern "C" fn next(frame: *mut Frame) -> *mut Frame {
    let current = CURRENT.load(Relaxed);
    let next = (current + 1) % THREADS.load(Relaxed);
    FRAMES[current].store(frame, Relaxed);
    CURRENT.store(next, Relaxed);
    SWITCHES.fetch_add(1, Relaxed);
    FRAMES[next].load(Relaxed)
}

/// Needs more register windows than there are.
#[inline(never)]
fn deep(depth: u32, seed: u32) -> u32 {
    if depth == 0 {
        return black_box(seed);
    }
    black_box(deep(black_box(depth - 1), seed ^ depth)) ^ depth
}

fn work(thread: usize) {
    let seed = thread as u32 * 0x1234_5678 + ROUNDS[thread].load(Relaxed) * 4099;
    // SAFETY: it only uses registers that a function may use.
    let wrong = unsafe { asm::check_registers(seed, 10) };
    let mut deep_wrong = 0;
    for _ in 0..20 {
        deep_wrong += u32::from(deep(24, seed) != seed);
    }
    WRONG.fetch_add(wrong + deep_wrong, Relaxed);
    ROUNDS[thread].fetch_add(1, Relaxed);
}

extern "C" fn worker(thread: usize) -> ! {
    loop {
        work(thread);
    }
}

extern "C" fn answer(_: usize) -> ! {
    loop {
        switch();
    }
}

fn switch() {
    interrupt::request_switch();
    while interrupt::switch_requested() {}
}

fn start(thread: usize, entry: extern "C" fn(usize) -> !) {
    // SAFETY: a thread that ran there before never gets another turn.
    let frame = unsafe {
        let top = (&raw mut STACKS[thread - 1]).add(1).cast();
        first_frame(top, entry, thread)
    };
    FRAMES[thread].store(frame, Relaxed);
}

fn run_for(ms: u64) -> u32 {
    WRONG.store(0, Relaxed);
    let end = auris_chip_esp32::timer::now() + ms * 1_000;
    while auris_chip_esp32::timer::now() < end {
        work(0);
    }
    WRONG.load(Relaxed)
}

pub fn run() {
    // An odd period, so that it hits all places in the loop.
    tick::also(true, false);
    tick::start(37);
    let wrong = run_for(500);
    tick::stop();
    let (count, _) = tick::seen();
    println!("{wrong} wrong registers in {count} interrupts");
    check(
        wrong == 0 && count > 10_000,
        "interrupts change no register",
    );

    start(1, worker);
    start(2, worker);
    // SAFETY: `next` only returns frames of these three threads, and each only once.
    unsafe { interrupt::set_switch(next) };
    tick::also(true, true);
    tick::start(53);
    let wrong = run_for(2_000);
    tick::also(false, false);
    tick::stop();
    // Only when it is not this thread's turn anywhere else, so nothing runs in between.
    while CURRENT.load(Relaxed) != 0 {}
    let rounds = [0, 1, 2].map(|thread: usize| ROUNDS[thread].load(Relaxed));
    let switches = SWITCHES.load(Relaxed);
    println!("{wrong} wrong registers in {switches} switches, rounds {rounds:?}");
    check(
        wrong == 0 && switches > 10_000 && rounds.iter().all(|&rounds| rounds > 50),
        "switches change no register of three threads",
    );

    THREADS.store(2, Relaxed);
    start(1, answer);
    wait_us(100);
    let (before, from) = (SWITCHES.load(Relaxed), cpu::cycles());
    for _ in 0..500 {
        switch();
    }
    let cycles = cpu::cycles().wrapping_sub(from) / 1_000;
    let switches = SWITCHES.load(Relaxed) - before;
    println!("a switch on request takes {cycles} cycles");
    check(switches == 1_000, "each request switches once");

    let masked = cpu::masked(|| {
        interrupt::request_switch();
        wait_us(10);
        SWITCHES.load(Relaxed) - before
    });
    while interrupt::switch_requested() {}
    // The other thread has answered.
    let after = SWITCHES.load(Relaxed) - before;
    check(
        masked == 1_000 && after == 1_002,
        "a switch waits while interrupts are masked",
    );
}
