//! Seals and opens messages as the ESP32 would, and looks at what a test on a computer cannot see: which
//! secrets stay in memory, whether the time says how much of a tag was right, and the stack.
//!
//! `scripts/emulator.sh seal-test 120 "seal tests done"`
//!
//! The numbers of instructions are those of the emulator, where each takes 4 ns. It reads the memory of the
//! whole chip, but writes nothing outside its own.
#![no_std]
#![no_main]

use core::{
    array,
    hint::black_box,
    ptr,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use auris::{Duration, Priority, Stack, Thread, ThreadCx, println};
use auris_chip_esp32::cpu::{cycles, masked};
use auris_seal::{
    ADDED,
    Characteristic::{self, Reply, Request, Telemetry},
    Ended, Keys, SEALED_MAX, Sealing, Side,
};

const SIZE: usize = 40 * 1024;
static STACK: Stack<SIZE> = Stack::new();
static MAIN: Thread = Thread::new("main", Priority::new(5), &STACK, main);
static OTHER_STACK: Stack<2048> = Stack::new();
static OTHER: Thread = Thread::new("other", Priority::new(9), &OTHER_STACK, interrupt);
auris::app!(MAIN, OTHER);

/// How long the other thread sleeps, in microseconds. 0 for 5 ms, which is almost never.
static EVERY_US: AtomicU32 = AtomicU32::new(0);
static INTERRUPTS: AtomicU32 = AtomicU32::new(0);

/// Interrupts the main thread again and again, so that its registers go to its stack in the middle of the work.
fn interrupt(cx: ThreadCx) -> ! {
    loop {
        match EVERY_US.load(Relaxed) {
            0 => cx.sleep(Duration::from_millis(5)),
            // Not always at the same places.
            us => cx.sleep(Duration::from_micros(
                (us + INTERRUPTS.fetch_add(1, Relaxed) * 7 % 31).into(),
            )),
        }
    }
}

const PAINT: u32 = 0xC7C7_C7C7;
/// The memory that holds data, with the part that the ROM uses.
const MEMORY: (usize, usize) = (0x3FFB_0000, 0x4000_0000);

fn stack_bottom() -> usize {
    // The kernel keeps a mark at the end of each stack.
    &raw const STACK as usize + 64
}

/// About where the stack of the caller ends.
#[inline(always)]
fn here() -> usize {
    let mark = 0u32;
    black_box(&raw const mark) as usize & !3
}

/// Paints the free part of the stack, does the work, and gives its instructions and the bytes of stack that it
/// used. The counter runs at 240 MHz, and each instruction takes 4 ns in the emulator.
#[inline(never)]
fn run(work: impl FnOnce()) -> (u32, usize) {
    let top = here() - 256;
    masked(|| {
        for at in (stack_bottom()..top).step_by(4) {
            // SAFETY: below everything that this thread uses now, and without interrupts.
            unsafe { ptr::write_volatile(at as *mut u32, PAINT) }
        }
        let start = cycles();
        work();
        let took = cycles().wrapping_sub(start);
        // SAFETY: as above.
        let used = |at: &usize| unsafe { ptr::read_volatile(*at as *const u32) } != PAINT;
        let deepest = (stack_bottom()..top).step_by(4).find(used).unwrap_or(top);
        (
            (u64::from(took) * 25).div_ceil(24) as u32,
            top + 256 - deepest,
        )
    })
}

/// Hides a secret in the list of those to look for. No two become the same. Reversing its bits is not enough:
/// the compiler reverses them back to compare, an interrupt then puts that on the stack, and the search finds
/// itself.
fn hidden(word: u32) -> u32 {
    word.wrapping_mul(0x9E37_79B1)
}

/// Secrets to look for, 4 bytes each.
struct Secrets {
    hidden: [u32; 320],
    count: usize,
}

impl Secrets {
    const fn new() -> Self {
        Self {
            hidden: [0; 320],
            count: 0,
        }
    }

    fn add(&mut self, bytes: &[u8]) {
        for word in bytes.chunks_exact(4) {
            let word = hidden(u32::from_le_bytes([word[0], word[1], word[2], word[3]]));
            if !self.hidden[..self.count].contains(&word) {
                self.hidden[self.count] = word;
                self.count += 1;
            }
        }
    }

    /// Calls `each` with the place in the list for every one that is in the memory, at any address.
    fn search(&self, mut each: impl FnMut(usize)) {
        let mut first = [false; 256];
        for word in &self.hidden[..self.count] {
            first[usize::from(*word as u8)] = true;
        }
        // SAFETY: all of `MEMORY` can be read.
        let read = |at: usize| unsafe { ptr::read_volatile(at as *const u32) };
        let mut last = read(MEMORY.0);
        for at in (MEMORY.0 + 4..MEMORY.1).step_by(4) {
            let next = read(at);
            // Most of the memory.
            if next == 0 && last == 0 {
                continue;
            }
            for shift in [0, 8, 16, 24] {
                let word = (((u64::from(next) << 32) | u64::from(last)) >> shift) as u32;
                let word = hidden(word);
                if first[usize::from(word as u8)]
                    && let Some(place) = self.hidden[..self.count].iter().position(|w| *w == word)
                {
                    each(place);
                }
            }
            last = next;
        }
    }

    /// Leaves out what is in memory without any secret there, such as 00000000.
    fn without_known(&mut self) {
        let mut known = [false; 320];
        self.search(|place| known[place] = true);
        let mut kept = 0;
        for i in 0..self.count {
            if !known[i] {
                self.hidden[kept] = self.hidden[i];
                kept += 1;
            }
        }
        self.hidden[kept..].fill(0);
        self.count = kept;
    }
}

const FROM_APP: u32 = 1;
const FROM_DEVICE: u32 = 2;
const TEXT: u32 = 3;
const LENGTH: usize = 100;

/// Makes a key or a text in its place, so that no other copy of it waits in memory.
#[inline(never)]
fn fill(out: &mut [u8], seed: u32) {
    let mut x = black_box(seed);
    for byte in out {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        // SAFETY: it is a reference.
        unsafe { ptr::write_volatile(byte, (x >> 24) as u8) }
    }
}

fn clear(bytes: &mut [u8]) {
    for byte in bytes {
        // SAFETY: it is a reference.
        unsafe { ptr::write_volatile(byte, 0) }
    }
}

/// Starts with keys made from these numbers.
#[inline(never)]
fn start_with(sealing: &mut Sealing, side: Side, app: u32, device: u32) {
    let (mut from_app, mut from_device) = ([0; 16], [0; 16]);
    fill(&mut from_app, app);
    fill(&mut from_device, device);
    let keys = Keys {
        from_app: &mut from_app,
        from_device: &mut from_device,
    };
    sealing.start(side, keys).unwrap();
}

fn start(sealing: &mut Sealing, side: Side) {
    start_with(sealing, side, FROM_APP, FROM_DEVICE);
}

fn timed<R>(work: impl FnOnce() -> R) -> (u32, R) {
    masked(|| {
        let start = cycles();
        let result = work();
        (cycles().wrapping_sub(start), result)
    })
}

/// Seals the text of the tests into `out`, and clears that text.
#[inline(never)]
fn seal(sealing: &mut Sealing, on: Characteristic, out: &mut [u8; SEALED_MAX]) {
    let mut text = [0; LENGTH];
    fill(&mut text, TEXT);
    sealing.sender.seal(on, &text, out).unwrap();
    clear(&mut text);
}

struct Test {
    failed: u32,
}

impl Test {
    fn check(&mut self, good: bool, what: &str) {
        println!("{} {what}", if good { "pass" } else { "FAIL" });
        self.failed += u32::from(!good);
    }
}

/// Two examples of proposals/connect-sealing.md.
fn examples(test: &mut Test, app: &mut Sealing, device: &mut Sealing) {
    for (side, sealing) in [(Side::App, &mut *app), (Side::Device, &mut *device)] {
        let keys = Keys {
            from_app: &mut array::from_fn(|i| 0xA0 + i as u8),
            from_device: &mut array::from_fn(|i| 0xD0 + i as u8),
        };
        sealing.start(side, keys).unwrap();
    }
    let request = [
        0x01, 0x00, 0x00, 0x00, 0xC7, 0x7F, 0xF0, 0xAC, 0x79, 0x02, 0xD1, 0x01, 0x1D, 0x4E, 0xE7,
        0xA6, 0x69, 0xCF, 0xF1, 0xB5, 0x50, 0x5D, 0xE3, 0x17, 0x7A, 0x99, 0x71,
    ];
    let reply = [
        0x01, 0x00, 0x00, 0x00, 0x61, 0x2C, 0x82, 0x6C, 0x88, 0xAE, 0x58, 0x31, 0xF6, 0x5E, 0x72,
        0xD9, 0xD5, 0x87, 0x0B, 0xB7, 0xB1, 0xB4, 0x27, 0x25,
    ];
    let mut out = [0; SEALED_MAX];
    let text = &[0x40, 1, 7, 0, 0x28, 0xF4, 1];
    let sealed = app.sender.seal(Request, text, &mut out) == Ok(&request);
    let opened = device.receiver.open(Request, &mut out[..request.len()]) == Ok(text);
    test.check(sealed && opened, "the request of the proposal");
    let text = &[0x40, 0x81, 7, 0];
    let sealed = device.sender.seal(Reply, text, &mut out) == Ok(&reply);
    let opened = app.receiver.open(Reply, &mut out[..reply.len()]) == Ok(text);
    test.check(sealed && opened, "the reply of the proposal");
}

/// The stack and the instructions of each step.
fn cost(app: &mut Sealing, device: &mut Sealing) {
    println!("Sealing holds {} bytes", size_of::<Sealing>());
    let mut text = [0; 488];
    fill(&mut text, TEXT);
    let mut keys = [[1; 16], [2; 16]];
    let [from_app, from_device] = &mut keys;
    let keys = Keys {
        from_app,
        from_device,
    };
    let (took, stack) = run(|| device.start(Side::Device, keys).unwrap());
    println!("start: {took} instructions, {stack} bytes of stack");
    let (took, stack) = run(|| device.end());
    println!("end: {took} instructions, {stack} bytes of stack");
    for length in [4, 16, LENGTH, 244, 488] {
        let mut out = [0; SEALED_MAX];
        start(app, Side::App);
        start(device, Side::Device);
        let text = &text[..length];
        let mut good = false;
        let (sealed, seal_stack) = run(|| good = app.sender.seal(Request, text, &mut out).is_ok());
        assert!(good);
        let out = &mut out[..length + ADDED];
        let (opened, open_stack) = run(|| good = device.receiver.open(Request, out).is_ok());
        assert!(good && out[4..][..length] == *text);
        println!(
            "text of {length}: seal {sealed} instructions, {seal_stack} bytes of stack; open {opened}, {open_stack}"
        );
    }
}

/// The least and the most cycles. Each time is that of 25 runs without a pause. One instruction more in each
/// would be 24 cycles more, and reading the counter is wrong by one at most.
struct Range(u32, u32);

impl Range {
    /// Fails if one of the runs does.
    fn add(&mut self, mut run: impl FnMut() -> bool) -> bool {
        let (took, good) = timed(|| (0..25).fold(true, |good, _| good & run()));
        *self = Self(self.0.min(took), self.1.max(took));
        good
    }

    fn is_one(&self) -> bool {
        self.1 - self.0 <= 1
    }
}

fn time(test: &mut Test, app: &mut Sealing, device: &mut Sealing) {
    // To clear earlier keys would take time too.
    device.end();
    let mut out = [0; SEALED_MAX];
    start(app, Side::App);
    seal(app, Request, &mut out);
    app.end();
    let sealed = &out[..LENGTH + ADDED];
    let mut range = Range(u32::MAX, 0);
    let mut refused = true;
    // One bit, the first bytes, the last bytes.
    for change in 0..160 {
        let mut wrong = [0; LENGTH + ADDED];
        wrong.copy_from_slice(sealed);
        let tag = &mut wrong[LENGTH + 4..];
        match change {
            0..128 => tag[change / 8] ^= 1 << (change % 8),
            128..144 => tag[..change - 127].iter_mut().for_each(|b| *b = !*b),
            _ => tag[change - 144..].iter_mut().for_each(|b| *b = !*b),
        }
        let mut buffer = wrong;
        refused &= range.add(|| {
            buffer.copy_from_slice(&wrong);
            start(device, Side::Device);
            device.receiver.open(Request, &mut buffer) == Err(Ended)
        });
        refused &= buffer == [0; LENGTH + ADDED];
        device.end();
    }
    println!(
        "160 wrong tags, 25 times each: {} to {} cycles",
        range.0, range.1
    );
    test.check(
        refused,
        "every wrong tag is refused, and the buffer is clear",
    );
    test.check(
        range.is_one(),
        "every wrong tag takes the same number of instructions",
    );

    let mut range = Range(u32::MAX, 0);
    let mut good = true;
    for seed in 0..64 {
        let mut text = [seed as u8 * 255; LENGTH];
        if seed > 1 {
            fill(&mut text, seed * 3 + 100);
        }
        let (key, other) = (seed * 3 + 101, seed * 3 + 102);
        good &= range.add(|| {
            start_with(app, Side::App, key, other);
            start_with(device, Side::Device, key, other);
            let sealed = app.sender.seal(Request, &text, &mut out).is_ok();
            let out = &mut out[..LENGTH + ADDED];
            sealed && device.receiver.open(Request, out).is_ok()
        });
        good &= out[4..][..LENGTH] == text;
        app.end();
        device.end();
    }
    println!(
        "64 keys and texts, 25 times each: {} to {} cycles",
        range.0, range.1
    );
    test.check(good, "they are sealed and opened");
    test.check(
        range.is_one(),
        "every key and text takes the same number of instructions",
    );
}

/// Everything that nobody may find after a connection: the keys, all that AES makes from them, the text, what
/// hides the text, and the right tags.
#[inline(never)]
fn collect(secrets: &mut Secrets, app: &mut Sealing, device: &mut Sealing) {
    let mut bytes = [0; LENGTH];
    for seed in [FROM_APP, FROM_DEVICE] {
        fill(&mut bytes[..16], seed);
        secrets.add(&bytes[..16]);
    }
    fill(&mut bytes, TEXT);
    secrets.add(&bytes);
    start(app, Side::App);
    start(device, Side::Device);
    for on in [Request, Reply, Telemetry] {
        let mut out = [0; SEALED_MAX];
        seal(if on == Request { app } else { device }, on, &mut out);
        secrets.add(&out[LENGTH + 4..][..16]);
        for (byte, text) in out[4..].iter_mut().zip(&bytes) {
            *byte ^= text;
        }
        secrets.add(&out[4..][..LENGTH]);
        clear(&mut out);
    }
    // The keys of all rounds, as AES keeps them.
    let words = ptr::from_ref(device).cast::<u32>();
    for i in 0..size_of::<Sealing>() / 4 {
        // SAFETY: inside `device`, and a volatile read of memory that nobody else changes.
        let word = unsafe { ptr::read_volatile(words.add(i)) };
        // The others are counters and marks, or could be a time by accident.
        if !word.to_le_bytes().contains(&0) {
            secrets.add(&word.to_le_bytes());
        }
    }
    clear(&mut bytes);
    app.end();
    device.end();
}

/// Clears the stack below, where the tests themselves have left secrets.
#[inline(never)]
fn clear_stack() {
    let top = here() - 256;
    for at in (stack_bottom()..top).step_by(4) {
        // SAFETY: below everything that this thread uses now. An interrupt gives back what it uses.
        unsafe { ptr::write_volatile(at as *mut u32, 0) }
    }
}

/// How many secrets are in the memory after `work`, which has to clear what the test itself needs.
#[inline(never)]
fn left(secrets: &Secrets, work: impl FnOnce()) -> usize {
    clear_stack();
    work();
    let mut found = 0;
    secrets.search(|_| found += 1);
    found
}

/// A message with a wrong tag ends the connection. `sealed` has no right tag, so if that is in memory after
/// this, it comes from the calculation.
#[inline(never)]
fn wrong(device: &mut Sealing, sealed: &[u8; LENGTH + ADDED]) {
    let mut buffer = *sealed;
    start(device, Side::Device);
    assert!(device.receiver.open(Request, &mut buffer) == Err(Ended));
    // For the key of the sender.
    device.end();
}

/// A message goes from one side to the other, and then the connection ends.
#[inline(never)]
fn right(from: &mut Sealing, to: &mut Sealing, on: Characteristic) {
    let mut out = [0; SEALED_MAX];
    let (sender, receiver) = match on {
        Request => (Side::App, Side::Device),
        _ => (Side::Device, Side::App),
    };
    start(from, sender);
    start(to, receiver);
    seal(from, on, &mut out);
    to.receiver.open(on, &mut out[..LENGTH + ADDED]).unwrap();
    // The text belongs to the program now.
    clear(&mut out);
    from.end();
    to.end();
}

/// Leaves the text in the stack, below the place that the search itself needs.
#[inline(never)]
fn forgets() {
    let mut deep = [0; 1024];
    fill(&mut black_box(&mut deep)[..LENGTH], TEXT);
}

fn nothing_stays(test: &mut Test, cx: &ThreadCx, app: &mut Sealing, device: &mut Sealing) {
    let mut secrets = Secrets::new();
    collect(&mut secrets, app, device);
    // Clears the registers, where the list itself went through.
    start(app, Side::App);
    app.end();
    clear_stack();
    let all = secrets.count;
    secrets.without_known();
    println!(
        "looking for {} of {all} secrets, 4 bytes each",
        secrets.count
    );
    test.check(
        secrets.count + 5 > all,
        "the memory is clean before the search",
    );

    let mut sealed = [0; LENGTH + ADDED];
    start(app, Side::App);
    let mut out = [0; SEALED_MAX];
    seal(app, Request, &mut out);
    sealed[..LENGTH + 4].copy_from_slice(&out[..LENGTH + 4]);
    clear(&mut out);
    app.end();

    // The search has to find what is there, or it proves nothing.
    let found = left(&secrets, || start(device, Side::Device));
    println!("while the keys are in use, {found} are there");
    test.check(found >= 120, "the search finds keys that are in use");
    device.end();
    let found = left(&secrets, forgets);
    println!("of a text that nobody clears, {found} of 25 are there");
    test.check(
        found >= LENGTH / 4,
        "the search finds a text that nobody clears",
    );

    for (us, times) in [(0, 5), (40, 30)] {
        EVERY_US.store(us, Relaxed);
        cx.sleep(Duration::from_millis(20));
        let before = INTERRUPTS.load(Relaxed);
        let (mut after_wrong, mut after_right) = (0, 0);
        for _ in 0..times {
            after_wrong += left(&secrets, || wrong(device, &sealed));
            for on in [Request, Reply, Telemetry] {
                after_right += left(&secrets, || right(app, device, on));
            }
        }
        let interrupts = INTERRUPTS.load(Relaxed) - before;
        println!(
            "{times} times with {interrupts} interrupts: {after_wrong} and {after_right} left"
        );
        test.check(after_wrong == 0, "no secret stays after a wrong tag");
        test.check(
            after_right == 0,
            "no secret stays after right messages and the end",
        );
    }
    EVERY_US.store(0, Relaxed);
}

/// What a connection leaves in the stack and in the registers has to be the same for every key and text. This
/// also finds what is not in the list above, such as a sum in the middle of the calculation.
fn rest_is_the_same(test: &mut Test, app: &mut Sealing, device: &mut Sealing) {
    let mut first = [[0; REST]; 3];
    let mut different = [0; 3];
    let mut control = 0;
    for seed in 0..16 {
        for what in 0..3 {
            let mut out = [0; SEALED_MAX];
            let mut text = [0; LENGTH];
            let (key, other) = (seed * 3 + 101, seed * 3 + 102);
            fill(&mut text, seed * 3 + 100);
            start_with(app, Side::App, key, other);
            app.sender.seal(Request, &text, &mut out).unwrap();
            app.end();
            if what == 1 {
                out[LENGTH + 4] ^= 1;
            }
            let mut keys = [[0; 16]; 2];
            fill(&mut keys[0], key);
            fill(&mut keys[1], other);
            // Clears the registers from the work of the test.
            start(app, Side::App);
            app.end();
            clear_stack();
            let rest = rest_of(|| {
                let [from_app, from_device] = &mut keys;
                let keys = Keys {
                    from_app,
                    from_device,
                };
                device.start(Side::Device, keys).unwrap();
                let good = match what {
                    0 => device
                        .receiver
                        .open(Request, &mut out[..LENGTH + ADDED])
                        .is_ok(),
                    1 => device
                        .receiver
                        .open(Request, &mut out[..LENGTH + ADDED])
                        .is_err(),
                    _ => device.sender.seal(Reply, &text, &mut out).is_ok(),
                };
                device.end();
                assert!(good);
            });
            if seed == 0 {
                first[what] = rest;
            }
            different[what] += rest
                .iter()
                .zip(&first[what])
                .filter(|(a, b)| a != b)
                .count();
        }
        let rest = rest_of(|| start_with(device, Side::Device, seed * 3 + 101, seed * 3 + 102));
        control += usize::from(rest != first[0]);
        device.end();
    }
    println!(
        "16 keys and texts, words that differ after opening, a wrong tag, sealing: {different:?}"
    );
    test.check(
        different == [0; 3],
        "what is left does not depend on the keys and the text",
    );
    test.check(control == 16, "the comparison finds other work");
}

const REST: usize = 1024;

/// The chip has 64 registers and shows 16 of them at a time. So many calls inside each other bring all to the
/// stack, also what earlier functions have left in them.
#[inline(never)]
fn registers_to_stack(calls: u32) -> u32 {
    if calls == 0 {
        return 0;
    }
    black_box(registers_to_stack(calls - 1))
}

/// Does `work` without interrupts, and gives the stack below, with the registers.
#[inline(never)]
fn rest_of(work: impl FnOnce()) -> [u32; REST] {
    masked(|| {
        work();
        registers_to_stack(16);
        let top = here() - 64;
        // SAFETY: this is the stack of this thread, and nothing changes it now.
        array::from_fn(|i| unsafe { ptr::read_volatile((top - 4 * i) as *const u32) })
    })
}

fn main(cx: ThreadCx) -> ! {
    let mut test = Test { failed: 0 };
    let (mut app, mut device) = (Sealing::new(), Sealing::new());
    examples(&mut test, &mut app, &mut device);
    cost(&mut app, &mut device);
    time(&mut test, &mut app, &mut device);
    nothing_stays(&mut test, &cx, &mut app, &mut device);
    rest_is_the_same(&mut test, &mut app, &mut device);
    println!("seal tests done, {} failed", test.failed);
    cx.exit()
}
