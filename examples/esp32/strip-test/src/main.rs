//! A strip of 300 LEDs on a bare board. **Nothing may be connected to GPIO25 and GPIO26**, because the test
//! drives them.
//!
//! `scripts/run.sh strip-test 120 "strip tests done"`
//!
//! The input of a pin stays on while the pin is an output. So the remote control peripheral (RMT) measures
//! what is on the pin, in steps of 12.5 ns. It has room for 512 of the 7200 bits of a frame, so the frame is
//! sent again and again, and each time it listens a little later. In every frame, also outside of what it
//! can store, it notices a pause of more than 1.2 us.
//!
//! This does not show that real LEDs understand it, or that the times are right against another clock:
//! both sides have the same crystal.
#![no_std]
#![no_main]

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use auris::{
    Deadline, Duration, Queue, ThreadCx,
    device::{
        Error,
        light::v1::{Lights, Rgb},
        wait,
    },
    println,
};
use auris_boot::Flash;
use auris_chip_esp32::{
    TEST_SECTOR, cpu,
    flash::RomFlash,
    peripheral::{Claim, Peripheral},
    pin::Pin,
    reg, timer,
};
use auris_kernel_esp32::{bits::BitPin, flash::WindowedFlash};
use auris_radio_esp32::dropped_reports;
use auris_ws2812::{Bind, Options, Timing, Ws2812};

#[path = "../../radio-io-test/src/radio.rs"]
mod radio;

auris::board!();

const LEDS: usize = 300;
const BITS: usize = 24 * LEDS;
const PIN: Pin = Pin::new(25).expect("exists");
const SECOND: Pin = Pin::new(26).expect("exists");

static FAILED: AtomicU32 = AtomicU32::new(0);

fn check(passed: bool, name: &str) {
    println!("{} {name}", if passed { "pass" } else { "FAIL" });
    if !passed {
        FAILED.fetch_add(1, Relaxed);
    }
}

fn within(cx: &ThreadCx, ms: u64) -> Deadline {
    Deadline::at(cx.now() + Duration::from_millis(ms))
}

// The remote control peripheral, channel 0 with the memory of all eight.
const RMT: usize = 0x3FF5_6000;
const CONFIG: usize = RMT + 0x20;
const CONTROL: usize = RMT + 0x24;
const EVENTS: usize = RMT + 0xA0;
const FORGET: usize = RMT + 0xAC;
const ACCESS: usize = RMT + 0xF0;
const MEMORY: usize = RMT + 0x800;
const WORDS: usize = 512;
/// The memory belongs to the receiver, and the clock is that of 80 MHz.
const READY: u32 = 1 << 17 | 1 << 5;
const FROM_START: u32 = 1 << 2;
const RECEIVE: u32 = 1 << 1;
const ENDED: u32 = 1 << 1;
/// Steps of 12.5 ns without an edge that end a signal: 1.2 us. No level of a bit is that long.
const PAUSE: u32 = 96;
/// Where a pin is chosen for the input of channel 0.
const INPUT: usize = 0x3FF4_4130 + 4 * 83;

/// What the other thread does during a frame. Times are in microseconds.
#[derive(Clone, Copy, PartialEq)]
enum Job {
    /// Listens from so long after the start of the call on.
    Listen { from: u64, start: u64 },
    /// Keeps all interrupts away for 3 ms.
    Block,
}
static JOBS: Queue<Job, 1> = Queue::new();
/// When the line first paused, as the time since the start of the call.
static PAUSED: Queue<u64, 1> = Queue::new();
static ERASE: AtomicBool = AtomicBool::new(false);
static ERASED: AtomicU32 = AtomicU32::new(0);

#[auris::thread(priority = 8, stack = 2048)]
fn listener(cx: ThreadCx) -> ! {
    loop {
        match JOBS.receive(&cx, Deadline::NEVER) {
            Ok(Job::Listen { from, start }) => {
                let wait = (start + from).saturating_sub(timer::now());
                cx.sleep(Duration::from_micros(wait));
                // SAFETY: the test has the claim, and waits for the answer.
                unsafe {
                    reg::write(FORGET, u32::MAX);
                    reg::write(CONTROL, READY | RECEIVE);
                    // Gives up after 30 ms.
                    while reg::read(EVENTS) & ENDED == 0 && timer::now() < start + 30_000 {
                        cx.sleep(Duration::from_micros(100));
                    }
                }
                let _ = PAUSED.send(&cx, timer::now() - start, Deadline::NEVER);
            }
            Ok(Job::Block) => {
                cx.sleep(Duration::from_millis(3));
                let end = timer::now() + 3000;
                cpu::masked(|| while timer::now() < end {});
            }
            Err(_) => {}
        }
    }
}

/// Erases a sector of flash again and again, while it should.
#[auris::thread(priority = 5, stack = 4096)]
fn eraser(cx: ThreadCx) -> ! {
    // SAFETY: nothing else in this program uses flash commands while `ERASE` is set.
    let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
    loop {
        if ERASE.load(Relaxed) && flash.erase_sector(TEST_SECTOR.start).is_ok() {
            ERASED.fetch_add(1, Relaxed);
        }
        // Not always the same, or it would hide the same part of each frame from the listener.
        let pause = 1 + ERASED.load(Relaxed) * 5 % 12;
        cx.sleep(Duration::from_millis(pause.into()));
    }
}

/// What was seen of all frames of one check.
struct Seen {
    /// One bit for each bit of a frame that was compared.
    bits: [u32; BITS / 32],
    /// The shortest and the longest time, in steps of 12.5 ns: high of a 0 and a 1, low after a 0 and a 1.
    levels: [[u32; 2]; 4],
    frames: u32,
    wrong: u32,
}

impl Seen {
    const fn new() -> Self {
        Self {
            bits: [0; BITS / 32],
            levels: [[u32::MAX, 0]; 4],
            frames: 0,
            wrong: 0,
        }
    }

    fn compared(&self) -> usize {
        self.bits
            .iter()
            .map(|word| word.count_ones() as usize)
            .sum()
    }

    fn level(&mut self, which: usize, steps: u32) {
        let [least, most] = &mut self.levels[which];
        *least = steps.min(*least);
        *most = steps.max(*most);
    }
}

/// The steps of a 0 and of a 1 that the datasheet allows, high and then low.
type Times = [[[u32; 2]; 2]; 2];
/// 220 to 380 and 580 to 1000 ns, and 580 to 1000 ns both times.
const RECENT: Times = [[[18, 30], [47, 80]], [[47, 80], [47, 80]]];
/// 250 to 550 and 700 to 1000 ns, and the other way around.
const EARLY: Times = [[[20, 44], [56, 80]], [[56, 80], [20, 44]]];

/// The bit with this number, as the strip has to get it: green, red and blue, the highest first.
fn bit(colors: &[Rgb; LEDS], n: usize) -> bool {
    let Rgb { red, green, blue } = colors[n / 24];
    [green, red, blue][n / 8 % 3] << (n % 8) & 0x80 != 0
}

fn level(n: usize) -> (bool, u32) {
    // SAFETY: the test has the claim, and the receiver has stopped.
    let word = unsafe { reg::read(MEMORY + 4 * (n / 2)) } >> (16 * (n % 2));
    (word & 1 << 15 != 0, word & 0x7FFF)
}

/// Compares what was received with a part of the frame.
fn compare(
    seen: &mut Seen,
    colors: &[Rgb; LEDS],
    times: &Times,
    whole: bool,
) -> Result<(), &'static str> {
    // The first levels can have begun before it listened.
    let mut first = if whole { 0 } else { 2 };
    if !level(first).0 {
        first += 1;
    }
    let mut got = [false; WORDS];
    let mut count = 0;
    let mut ended = false;
    for n in (first..2 * WORDS - 1).step_by(2) {
        let ((high, up), (low, down)) = (level(n), level(n + 1));
        if up == 0 {
            if high {
                return Err("the line stayed high");
            }
            break;
        }
        if !high || low {
            return Err("two levels are the same");
        }
        let inside = |[least, most]: [u32; 2], steps| (least..=most).contains(&steps);
        // The low level of the last bit goes on, and its length is 0 here.
        let fits =
            |[high, low]: [[u32; 2]; 2]| inside(high, up) && (down == 0 || inside(low, down));
        let one = match times.map(fits) {
            [true, false] => false,
            [false, true] => true,
            _ => {
                println!("  {up} and {down} steps");
                return Err("a bit is outside the datasheet");
            }
        };
        seen.level(usize::from(one), up);
        if down != 0 {
            seen.level(2 + usize::from(one), down);
        }
        got[count] = one;
        count += 1;
        ended = down == 0;
        if ended {
            break;
        }
    }
    let got = &got[..count];
    let fits = |at: &usize| {
        got.iter()
            .enumerate()
            .all(|(n, &one)| one == bit(colors, at + n))
    };
    // It may only pause after the last bit.
    let at = if ended {
        Some(BITS - count).filter(fits)
    } else {
        (0..=BITS - count).find(fits)
    };
    let Some(at) = at else {
        println!("  {count} bits, and then a pause: {ended}");
        return Err("the bits are not those of the frame, or the line paused");
    };
    if whole && at != 0 {
        return Err("the frame does not begin with its first bit");
    }
    // Too few bits to know where they are, such as those at the end.
    if count >= 32 {
        (at..at + count).for_each(|n| seen.bits[n / 32] |= 1 << (n % 32));
    }
    Ok(())
}

/// Sends a frame with new colours, and listens from so many microseconds on.
fn frame(
    cx: &ThreadCx,
    strip: &mut impl Lights<Value = Rgb>,
    random: &mut u32,
    seen: &mut Seen,
    times: &Times,
    from: u64,
) -> Result<(), &'static str> {
    let colors: [Rgb; LEDS] = core::array::from_fn(|_| {
        *random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let [_, red, green, blue] = random.to_le_bytes();
        Rgb::new(red, green, blue)
    });
    // SAFETY: the test has the claim, and the receiver has stopped.
    unsafe {
        (0..WORDS).for_each(|n| reg::write(MEMORY + 4 * n, 0));
        reg::write(CONFIG, 8 << 24 | PAUSE << 8 | 1);
        reg::write(CONTROL, READY | FROM_START);
        reg::write(CONTROL, READY);
    }
    let start = timer::now();
    let job = Job::Listen { from, start };
    JOBS.send(cx, job, Deadline::NEVER)
        .map_err(|_| "no thread")?;
    if from == 0 {
        // So that it listens before the frame begins.
        cx.sleep(Duration::from_millis(1));
    }
    let sent = wait(strip.write(0, &colors));
    let took = timer::now() - start;
    let paused = PAUSED
        .receive(cx, within(cx, 100))
        .map_err(|_| "no thread")?;
    // SAFETY: as above.
    unsafe { reg::write(CONTROL, READY) };
    sent.map_err(|error| {
        println!("  {error:?}");
        "the call failed"
    })?;
    // Each bit takes 1.25 us, and the line rests for 280 us at the end.
    if paused < if from == 0 { 10_000 } else { 9000 } {
        println!("  after {paused} us");
        return Err("the line paused within the frame");
    }
    if took < 9280 {
        return Err("the call was over before the strip had it");
    }
    compare(seen, &colors, times, from == 0)
}

/// Sends frames and listens to another part each time, until each part had its turn so many times, or up to
/// eight times as often if bits are still missing. While flash is erased, the listener often comes too late.
fn frames(
    cx: &ThreadCx,
    strip: &mut impl Lights<Value = Rgb>,
    times: &Times,
    turns: u32,
    name: &str,
) {
    static RANDOM: AtomicU32 = AtomicU32::new(1);
    let mut random = RANDOM.load(Relaxed);
    let mut seen = Seen::new();
    for turn in 0..8 * turns {
        if turn >= turns && seen.compared() == BITS {
            break;
        }
        for part in 0..20 {
            // 500 of the 640 us that fit, and not at the same places in each turn.
            let from = if part == 0 {
                0
            } else {
                part * 500 - 300 + u64::from(turn * 37 % 100)
            };
            seen.frames += 1;
            if let Err(why) = frame(cx, strip, &mut random, &mut seen, times, from) {
                seen.wrong += 1;
                if seen.wrong <= 5 {
                    println!("  frame {}, from {from} us: {why}", seen.frames);
                }
            }
        }
    }
    RANDOM.store(random, Relaxed);
    let compared = seen.compared();
    println!(
        "  {} frames, {} wrong, {compared} of {BITS} bits compared, high {:?} {:?} and low {:?} {:?} steps of 12.5 ns",
        seen.frames, seen.wrong, seen.levels[0], seen.levels[1], seen.levels[2], seen.levels[3]
    );
    check(seen.wrong == 0 && compared == BITS, name);
}

/// A frame whose interrupts come too late ends with an error and a low line, and the next one is right.
fn late(cx: &ThreadCx, strip: &mut impl Lights<Value = Rgb>) {
    let start = timer::now();
    let sent = JOBS.send(cx, Job::Block, Deadline::NEVER).is_ok();
    let result = wait(strip.fill(Rgb::WHITE));
    let took = timer::now() - start;
    check(
        sent && result == Err(Error::Timeout) && !PIN.read(),
        "a frame that could not go on is an error, and the line is low",
    );
    // The interrupts were away until 6 ms after the start, and the strip needs 280 us.
    println!("  it took {took} us");
    check(took >= 6280, "the line has rested after the error");
    frames(cx, strip, &RECENT, 1, "the next frames are right");
}

auris::app!(test::THREAD, listener::THREAD, eraser::THREAD);

#[auris::thread(priority = 10, stack = 12288)]
fn test(cx: ThreadCx) -> ! {
    run(&cx);
    cx.exit()
}

fn run(cx: &ThreadCx) {
    println!("\nstrip test");
    let mut board = board::Board::take().expect("only this thread takes the board");
    let rmt = Claim::take(Peripheral::Rmt).expect("nobody else has it");
    // SAFETY: the claim is ours, and only it takes this input.
    unsafe {
        reg::write(ACCESS, 1);
        reg::write(INPUT, 1 << 7 | u32::from(PIN.number()));
    }
    check(!PIN.read(), "the line is low at first");
    let mut strip = board.strip.in_thread(cx);
    let strip = &mut strip;
    frames(cx, strip, &RECENT, 3, "300 LEDs are inside the datasheet");
    late(cx, strip);

    ERASE.store(true, Relaxed);
    frames(cx, strip, &RECENT, 5, "also while flash is erased");
    ERASE.store(false, Relaxed);
    // The last one ends.
    cx.sleep(Duration::from_millis(500));
    let erased = ERASED.load(Relaxed);
    println!("  {erased} sectors erased");
    check(erased > 0, "flash was erased meanwhile");

    // SAFETY: the other thread has stopped using it.
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    let radio = radio::start(cx, &mut flash);
    radio::advertise(cx, &radio, true);
    frames(cx, strip, &RECENT, 10, "also while the radio advertises");
    radio::advertise(cx, &radio, false);
    radio::listen(cx, &radio, true);
    frames(cx, strip, &RECENT, 10, "also while the radio listens");
    let mut reports = 0;
    while let Ok(packet) = radio.receive(cx, within(cx, 50)) {
        reports += u32::from(packet[..2] == [radio::EVENT, radio::LE_EVENT]);
        if reports > 1000 {
            break;
        }
    }
    let dropped = dropped_reports();
    println!("  {reports} reports of others, and {dropped} dropped");
    radio::listen(cx, &radio, false);

    // SAFETY: as above.
    unsafe { reg::write(INPUT, 1 << 7 | u32::from(SECOND.number())) };
    let mut second = BitPin::new(SECOND);
    let bind = Bind {
        data: second.in_thread(cx),
    };
    let options = Options {
        timing: Timing::Early,
    };
    let mut early: Ws2812<_, (), LEDS> = Ws2812::new(bind, (), options);
    frames(cx, &mut early, &EARLY, 1, "the earlier datasheet too");
    drop(rmt);

    for thread in (0..auris_kernel::MAX_THREADS).filter_map(auris_kernel::info) {
        let (used, size) = (thread.stack_used, thread.stack_size);
        println!("stack of {}: {used} of {size} bytes used", thread.name);
    }
    match FAILED.load(Relaxed) {
        0 => println!("strip tests done, all passed"),
        failed => println!("strip tests done, {failed} FAILED"),
    }
}
