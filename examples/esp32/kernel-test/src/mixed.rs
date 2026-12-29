//! A thread that waits was either interrupted or has called the kernel, and what it left on its
//! stack differs. Here threads of both kinds follow each other in every order, while interrupts of
//! level 1 to 3 come at any moment.

use core::{
    arch::asm,
    hint::black_box,
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
};

use auris_chip_esp32::{cpu::cycles, interrupt::Source};
use auris_kernel::*;
use auris_kernel_esp32::{
    in_interrupt,
    measure::{IN_VAIN, SWITCHES},
};
use auris_runtime_esp32::{
    interrupt::{self, Level},
    println,
};

use crate::{
    GIVE_WAY, MODE, PING, PONG, ms,
    registers::{check_call, check_registers},
    report,
};

/// The processor's own timers 0 and 1, which interrupt at level 1 and 3.
const TIMER_1: usize = 6;
const TIMER_3: usize = 15;
const LEVEL_2: Source = Source::SOFTWARE[2];

const WORKERS: usize = 3;
const ENOUGH: u32 = 1_500_000;

static STOP: AtomicBool = AtomicBool::new(false);
static ENDED: Semaphore = Semaphore::new(0);
static HEARD: Semaphore = Semaphore::new(0);
static WRONG: AtomicU32 = AtomicU32::new(0);
/// Interrupts of level 1 to 3.
static SEEN: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
/// First runs of a thread, after a call and after an interrupt.
static FIRST: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

/// Different each time, also between two runs, because the time goes in.
pub fn random(below: u32) -> u32 {
    static LAST: AtomicU32 = AtomicU32::new(0);
    let next = LAST.load(Relaxed).wrapping_mul(1_664_525) ^ cycles();
    LAST.store(next, Relaxed);
    (next >> 12) % below
}

fn set_timer_1(after: u32) {
    // SAFETY: only this module uses the timer.
    unsafe { asm!("wsr.ccompare0 {0}", "rsync", in(reg) cycles().wrapping_add(after)) };
}
fn set_timer_3(after: u32) {
    // SAFETY: as above.
    unsafe { asm!("wsr.ccompare1 {0}", "rsync", in(reg) cycles().wrapping_add(after)) };
}

fn on_timer_1() {
    set_timer_1(3_000 + random(20_000));
    any_of_these(1);
}
fn on_level_2() {
    LEVEL_2.clear();
    any_of_these(2);
}
fn on_timer_3() {
    set_timer_3(3_000 + random(20_000));
    any_of_these(3);
}

fn any_of_these(level: usize) {
    SEEN[level - 1].fetch_add(1, Relaxed);
    // SAFETY: called by handlers of level 1 to 3 only.
    unsafe {
        in_interrupt(|isr| match random(4) {
            0 => isr.give_way(),
            1 => {
                HEARD.release_from_isr(isr);
            }
            2 if level != 2 => LEVEL_2.raise(),
            _ => {}
        });
    }
}

fn thread() -> ThreadCx {
    // SAFETY: only threads call this. An entry function could have handed it down.
    unsafe { ThreadCx::new() }
}

/// Runs `f` with this level and those below masked.
fn masked(level: u32, f: impl FnOnce()) {
    let state: u32;
    // SAFETY: delays interrupts, and puts the state back below.
    unsafe {
        match level {
            1 => asm!("rsil {0}, 1", out(reg) state),
            2 => asm!("rsil {0}, 2", out(reg) state),
            _ => asm!("rsil {0}, 3", out(reg) state),
        }
    }
    f();
    // SAFETY: as above.
    unsafe { asm!("wsr.ps {0}", "rsync", in(reg) state) };
}

extern "C" fn give_way() {
    thread().give_way();
}
extern "C" fn give_way_while_masked() {
    masked(1 + random(3), || thread().give_way());
}
/// The interrupt comes before, in, or after the critical section of the call, or in the switch. If it
/// comes in the critical section, it runs between that and the switch.
extern "C" fn give_way_as_an_interrupt_comes() {
    set_timer_3(20 + random(1_500));
    thread().give_way();
}

/// Needs more register windows than there are, and keeps a sum in every one of them.
#[inline(never)]
fn deep(depth: u32, sum: f32, f: extern "C" fn()) -> f32 {
    let sum = black_box(sum) * 1.000_1 + 0.1;
    if depth == 0 {
        f();
        return sum;
    }
    let deeper = deep(black_box(depth - 1), sum, f);
    deeper * 0.999 + sum
}
extern "C" fn nothing() {}

extern "C" fn child(way: usize) -> ! {
    let wrong = check_call(0xC0FF_EE00 + way as u32, give_way);
    WRONG.fetch_add(wrong, Relaxed);
    FIRST[way].fetch_add(1, Relaxed);
    thread().exit()
}

/// Starts a more urgent thread, which runs at once, and waits until it has ended.
fn start_child(number: usize, way: usize) {
    static STACKS: [Stack<1536>; WORKERS] = [const { Stack::new() }; WORKERS];
    let stack = &STACKS[number];
    let mut id = None;
    let mut start = || {
        // SAFETY: only this worker uses the stack, and the last child has left it.
        let result = unsafe {
            spawn_raw(
                "child",
                Priority::new(7),
                core::ptr::from_ref(stack).cast_mut().cast(),
                size_of_val(stack),
                child,
                way,
            )
        };
        id = Some(result.unwrap());
    };
    if way == 0 {
        start()
    } else {
        masked(3, start)
    }
    while id.is_some_and(|id| id.priority().is_some()) {}
}

extern "C" fn worker(number: usize) -> ! {
    let cx = thread();
    // SAFETY: sets the rounding mode, which differs between the workers.
    unsafe { asm!("wur.fcr {0}", in(reg) number + 1) };
    let expected = deep(20, 0.3, nothing).to_bits();
    let mut wrong = 0;
    let mut round = number as u32;
    while !STOP.load(Relaxed) {
        round = round.wrapping_add(0x1234_5677);
        wrong += check_call(round, give_way);
        wrong += check_call(!round, give_way);
        match random(8) {
            // SAFETY: the interrupt is enabled, and `run` has set its mode.
            0 => wrong += unsafe { check_registers(round, 1 + random(3)) },
            1 => wrong += check_call(round, give_way_while_masked),
            2 => wrong += check_call(round, give_way_as_an_interrupt_comes),
            n @ 3..=5 => {
                let f = [
                    give_way,
                    give_way_while_masked,
                    give_way_as_an_interrupt_comes,
                ][n as usize - 3];
                // SAFETY: as above.
                unsafe { asm!("wur.fcr {0}", in(reg) number + 1) };
                wrong += u32::from(deep(20, 0.3, f).to_bits() != expected);
            }
            6 if random(8) == 0 => start_child(number, random(2) as usize),
            // Long enough to be interrupted in Rust code too.
            _ => wrong += u32::from(deep(random(20), 0.1, nothing) <= 0.0),
        }
        if wrong != 0 {
            WRONG.fetch_add(wrong, Relaxed);
            wrong = 0;
        }
    }
    ENDED.release(&cx);
    cx.exit()
}

/// Waits in a call, and only interrupts wake it.
extern "C" fn listener(_: usize) -> ! {
    let cx = thread();
    extern "C" fn wait() {
        HEARD.acquire(&thread(), Deadline::NEVER).unwrap();
    }
    while !STOP.load(Relaxed) {
        WRONG.fetch_add(check_call(0x0BAD_CAFE, wait), Relaxed);
    }
    ENDED.release(&cx);
    cx.exit()
}

/// Switches since the start, by what the old and the new thread did: 0 for interrupted, 1 for calling.
pub fn kinds() -> [[u32; 2]; 2] {
    [0, 1].map(|from: usize| [0, 1].map(|to: usize| SWITCHES[from][to].load(Relaxed)))
}

/// How many interrupts of this module have come.
pub fn interrupts() -> u32 {
    SEEN.iter().map(|n| n.load(Relaxed)).sum()
}

/// A switch that is due while interrupts are masked comes right after that, and no earlier. Nothing
/// else interrupts here that could make up for a request that was lost.
fn late_switches(cx: &ThreadCx) {
    let mut ok = true;
    for n in 0..300 {
        PONG.store(0, Relaxed);
        masked(1 + n % 3, || {
            PING.release(cx);
            // Longer than an interrupt needs to arrive.
            let from = cycles();
            while cycles().wrapping_sub(from) < 500 {}
            ok &= PONG.load(Relaxed) == 0;
        });
        let from = cycles();
        while cycles().wrapping_sub(from) < 2_400 {}
        ok &= PONG.load(Relaxed) != 0;
    }
    report("a switch waits while interrupts are masked", ok);
}

/// Lets the handlers of [`run`] interrupt at any moment while `work` runs. Only after `run`.
pub fn disturbed(work: impl FnOnce()) {
    set_timer_1(1_000);
    set_timer_3(1_000);
    interrupt::enable(1 << TIMER_1 | 1 << TIMER_3);
    work();
    interrupt::disable(1 << TIMER_1 | 1 << TIMER_3);
}

pub fn run(cx: &ThreadCx) {
    late_switches(cx);
    static STACKS: [Stack<2048>; WORKERS + 1] = [const { Stack::new() }; WORKERS + 1];
    MODE.store(GIVE_WAY, Relaxed);
    let before = kinds();
    let in_vain = IN_VAIN.load(Relaxed);
    for (number, stack) in STACKS.iter().enumerate() {
        let (name, priority, entry): (_, _, extern "C" fn(usize) -> !) = match number {
            WORKERS => ("listener", 8, listener),
            _ => ("worker", 5, worker),
        };
        // SAFETY: each stack is a static that only this thread gets, and this runs once.
        unsafe {
            spawn_raw(
                name,
                Priority::new(priority),
                core::ptr::from_ref(stack).cast_mut().cast(),
                size_of_val(stack),
                entry,
                number,
            )
        }
        .unwrap();
    }
    interrupt::connect(LEVEL_2, Level::Two, on_level_2);
    interrupt::set_handler(TIMER_1, on_timer_1);
    interrupt::set_handler(TIMER_3, on_timer_3);
    set_timer_1(1_000);
    set_timer_3(1_000);
    interrupt::enable(1 << TIMER_1 | 1 << TIMER_3);

    let start = cx.now();
    let count = || {
        let mut kinds = kinds();
        for (now, before) in kinds
            .as_flattened_mut()
            .iter_mut()
            .zip(before.as_flattened())
        {
            *now -= before;
        }
        kinds
    };
    while count().as_flattened().iter().sum::<u32>() < ENOUGH && cx.now() - start < ms(60_000) {
        cx.sleep(ms(50));
    }
    let took = (cx.now() - start).as_micros() / 1000;
    for t in (0..MAX_THREADS).filter_map(info) {
        if ["worker", "listener", "child"].contains(&t.name) {
            println!(
                "     stack {}: {} of {}",
                t.name, t.stack_used, t.stack_size
            );
        }
    }
    STOP.store(true, Relaxed);
    HEARD.release(cx);
    let all_ended =
        (0..=WORKERS).all(|_| ENDED.acquire(cx, Deadline::at(cx.now() + ms(500))).is_ok());
    interrupt::disable(1 << TIMER_1 | 1 << TIMER_3);
    // Each of them says so just before it ends. A later test needs their places in the kernel.
    cx.sleep(ms(1));

    let kinds = count();
    let [seen_1, seen_2, seen_3] = [0, 1, 2].map(|n: usize| SEEN[n].load(Relaxed));
    let first = [0, 1].map(|n: usize| FIRST[n].load(Relaxed));
    let in_vain = IN_VAIN.load(Relaxed) - in_vain;
    println!("     {took} ms, interrupts of level 1 to 3: {seen_1}, {seen_2}, {seen_3}");
    for (from, to) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
        let name = |n: usize| ["interrupted", "calling"][n];
        println!("     {} to {}: {}", name(from), name(to), kinds[from][to]);
    }
    println!(
        "     first runs after a call {}, after an interrupt {}",
        first[0], first[1]
    );
    println!("     switched by an interrupt just before the call did: {in_vain}");
    report(
        "mixed switches change no register",
        WRONG.load(Relaxed) == 0,
    );
    report("mixed threads all end", all_ended);
    report(
        "a million mixed switches, and enough of every kind",
        kinds.as_flattened().iter().sum::<u32>() >= 1_000_000
            && kinds.as_flattened().iter().all(|&n| n >= 20_000)
            && [seen_1, seen_2, seen_3].iter().all(|&n| n >= 5_000)
            && first.iter().all(|&n| n >= 1_000)
            && in_vain >= 1_000,
    );
}
