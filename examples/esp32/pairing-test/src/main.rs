//! Pairs with the label code on the chip, ends the proof in every other way too, and then looks for its secrets in the
//! whole data RAM. The same phone then comes back with the key from its label code, and gets new Bluetooth keys. So
//! this program has both proofs. It also measures stack and instructions, and that a wrong proof takes the same number of
//! instructions whichever byte is wrong. The messages of the phone and all random numbers are fixed, from
//! `label_code.txt` and `known_phone.txt` in `crates/pairing/tests`, and the flash is simulated in RAM. So it needs
//! no phone, and changes nothing on a board.
//!
//! `scripts/emulator.sh pairing-test 300 "pairing-test: ok"`
#![no_std]
#![no_main]

use core::{
    hint::black_box,
    ptr,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use auris::{Duration, Priority, Stack, Thread, ThreadCx, println};
use auris_boot::{Flash, Region};
use auris_chip_esp32::cpu::{cycles, masked};
use auris_pairing::*;
use auris_storage::{Error, Layout, Storage};

const CASES: &str = include_str!("../../../../crates/pairing/tests/label_code.txt");
const KNOWN: &str = include_str!("../../../../crates/pairing/tests/known_phone.txt");

/// A value of the first case. Used in constants only, so that no secret is in RAM.
const fn value<const N: usize>(name: &str) -> [u8; N] {
    value_from(CASES.as_bytes(), 0, name)
}

/// The same from the last case for a known phone, which is about the phone of the first case above.
const fn known<const N: usize>(name: &str) -> [u8; N] {
    let text = KNOWN.as_bytes();
    let mut at = text.len() - 1;
    while !(text[at - 1] == b'\n' && text[at - 2] == b'\n') {
        at -= 1;
    }
    value_from(text, at, name)
}

const fn value_from<const N: usize>(text: &[u8], mut at: usize, name: &str) -> [u8; N] {
    let name = name.as_bytes();
    loop {
        let mut n = 0;
        while n < name.len() && text[at + n] == name[n] {
            n += 1;
        }
        if n == name.len() && text[at + n] == b' ' {
            at += n + 1;
            break;
        }
        while text[at] != b'\n' {
            at += 1;
        }
        at += 1;
    }
    let mut out = [0; N];
    let mut n = 0;
    while n < N {
        out[n] = digit(text[at + 2 * n]) << 4 | digit(text[at + 2 * n + 1]);
        n += 1;
    }
    assert!(text[at + 2 * N] == b'\n');
    out
}

const fn digit(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        _ => panic!("no hex digit"),
    }
}

static RECORD: [u8; CODE_RECORD] = value("record");
static HELLO: [u8; 10] = value("hello");
static WELCOME: [u8; 11] = value("welcome");
static SHARE: [u8; 66] = value("prove_2");
static ANSWER: [u8; CODE_ANSWER] = value("continue_2");
static CONFIRM: [u8; 33] = value("prove_3");
static Y: [u8; 32] = value("y");
static TO_APP: [u8; 32] = value("to_app");
static KNOWN_WELCOME: [u8; 11] = known("welcome");
static FIRST_MESSAGE: [u8; FIRST_PROVE] = known("first_prove");
static CONTINUE_MESSAGE: [u8; CONTINUE] = known("continue");
static SECOND_MESSAGE: [u8; SECOND_PROVE] = known("second_prove");
static NUMBER: [u8; 32] = known("device_number");
static KNOWN_TO_APP: [u8; 32] = known("to_app");
/// No two words are the same, so that the search knows them.
const fn numbers(mix: u8) -> [u8; 47] {
    let mut bond = [0; 47];
    let mut n = 0;
    while n < 40 {
        bond[n] = (n as u8).wrapping_mul(73) ^ mix;
        n += 1;
    }
    bond
}
const BOND: [u8; 47] = numbers(0xB6);
const NEW_BOND: [u8; 47] = numbers(0x3D);

/// The phone key as HMAC takes it.
const fn padded(pad: u8) -> [u8; 32] {
    let mut key: [u8; 32] = value("phone_key");
    let mut n = 0;
    while n < 32 {
        key[n] ^= pad;
        n += 1;
    }
    key
}

/// `w0*M`, which a phone sends that only guesses.
static GUESS: [u8; 66] = {
    let mut share = [CODE_SHARE; 66];
    let mut n = 0;
    while n < 65 {
        share[1 + n] = RECORD[52 + n + 65];
        n += 1;
    }
    share
};

/// No secret is ever in RAM as itself, because the search would find it there.
const MASK: u32 = 0x5AC3_96F1;
struct Secret {
    name: &'static str,
    /// Once as bytes, and once as the library keeps numbers: the lowest word first.
    words: [[u32; 8]; 2],
}

const fn secret<const N: usize>(name: &'static str, from: &str, skip: usize) -> Secret {
    masked_words(name, value::<N>(from), skip)
}

const fn masked_words<const N: usize>(name: &'static str, bytes: [u8; N], skip: usize) -> Secret {
    let mut words = [[0; 8]; 2];
    let mut n = 0;
    while n < 8 {
        let at = skip + n * 4;
        let four = [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
        words[0][n] = u32::from_le_bytes(four) ^ MASK;
        words[1][n] = u32::from_be_bytes(four) ^ MASK;
        n += 1;
    }
    Secret { name, words }
}

static SECRETS: [Secret; 21] = [
    secret::<32>("w0", "w0", 0),
    secret::<32>("y", "y", 0),
    secret::<64>("Z, x", "z", 0),
    secret::<64>("Z, y", "z", 32),
    secret::<64>("V, x", "v", 0),
    secret::<64>("V, y", "v", 32),
    secret::<32>("K_main", "main", 0),
    secret::<64>("K_confirmP", "confirm_keys", 0),
    secret::<64>("K_confirmV", "confirm_keys", 32),
    secret::<32>("K_shared", "shared", 0),
    secret::<32>("phone key", "phone_key", 0),
    secret::<32>("key to the app", "to_app", 0),
    secret::<32>("key to the device", "to_device", 0),
    masked_words("the Bluetooth keys, start", BOND, 0),
    masked_words("the Bluetooth keys, end", BOND, 8),
    masked_words("the new Bluetooth keys, start", NEW_BOND, 0),
    masked_words("the new Bluetooth keys, end", NEW_BOND, 8),
    masked_words("phone key with the inner pad", padded(0x36), 0),
    masked_words("phone key with the outer pad", padded(0x5C), 0),
    masked_words("later key to the app", known::<32>("to_app"), 0),
    masked_words("later key to the device", known::<32>("to_device"), 0),
];

/// All data RAM of the ESP32, with the memory of all threads, of interrupts and of the ROM.
const RAM: (usize, usize) = (0x3FFA_E000, 0x4000_0000);

/// Where the words of the secrets may be, by their lowest bits, so that the search is fast.
static mut FILTER: [u32; 512] = [0; 512];
fn place(masked: u32) -> (usize, u32) {
    let n = (masked ^ masked >> 14) as usize % (512 * 32);
    (n / 32, 1 << (n % 32))
}

/// Looks for each word of each secret at every address, in both orders of bytes. Counts the secrets of which it finds
/// any word, except in the simulated flash.
#[inline(never)]
fn search(when: &str, is_quiet: bool) -> usize {
    let mut found = [0u8; SECRETS.len()];
    // SAFETY: only this thread uses it.
    let filter = unsafe { &mut *(&raw mut FILTER) };
    if filter.iter().all(|&bits| bits == 0) {
        for word in SECRETS.iter().flat_map(|s| s.words.iter().flatten()) {
            let (at, bit) = place(*word);
            filter[at] |= bit;
        }
    }
    let flash = &raw const MEMORY as usize;
    let mut before = 0;
    for at in (RAM.0..RAM.1).step_by(4) {
        // SAFETY: all of this is data RAM, which can always be read.
        let word = unsafe { ptr::read_volatile(at as *const u32) };
        if (flash..flash + SIZE + 4).contains(&at) {
            before = 0;
            continue;
        }
        for shift in [0, 8, 16, 24] {
            let part = if shift == 0 {
                word
            } else {
                before >> shift | word << (32 - shift)
            };
            let part = part ^ MASK;
            let (n, bit) = place(part);
            if filter[n] & bit == 0 {
                continue;
            }
            for (secret, found) in SECRETS.iter().zip(&mut found) {
                if secret.words.iter().flatten().any(|&word| word == part) {
                    *found = found.saturating_add(1);
                }
            }
        }
        before = word;
    }
    let count = found.iter().filter(|&&n| n > 0).count();
    if !is_quiet {
        for (secret, n) in SECRETS.iter().zip(found).filter(|(_, n)| *n > 0) {
            println!("  {when}: {n} words of {} are left", secret.name);
        }
    }
    count
}

const SECTOR: u32 = 4096;
const SIZE: usize = 8 * SECTOR as usize;
static mut MEMORY: [u8; SIZE] = [0xFF; SIZE];

/// As a real flash: writing only clears bits. `fails` refuses all writes.
struct Simulated {
    fails: bool,
}
impl Flash for Simulated {
    type Error = ();
    fn read(&mut self, offset: u32, to: &mut [u8]) -> Result<(), ()> {
        // SAFETY: only this thread uses it, and `Storage` stays inside its region.
        let memory = unsafe { &*(&raw const MEMORY) };
        to.copy_from_slice(&memory[offset as usize..][..to.len()]);
        Ok(())
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), ()> {
        if self.fails {
            return Err(());
        }
        // SAFETY: as above.
        let memory = unsafe { &mut *(&raw mut MEMORY) };
        for (to, from) in memory[offset as usize..].iter_mut().zip(data) {
            *to &= from;
        }
        Ok(())
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), ()> {
        if self.fails {
            return Err(());
        }
        // SAFETY: as above.
        let memory = unsafe { &mut *(&raw mut MEMORY) };
        memory[offset as usize..][..SECTOR as usize].fill(0xFF);
        Ok(())
    }
}

const STACK: usize = 24 * 1024;
static MEASURED: Stack<STACK> = Stack::new();
static MAIN: Thread = Thread::new("main", Priority::new(5), &MEASURED, main);
auris::app!(MAIN);

const PAINT: u32 = 0xC7C7_C7C7;

struct Cost {
    instructions: u32,
    stack: usize,
    /// Words of the stack that this used and that are neither cleared nor painted now, and how far down the lowest is.
    left: usize,
    lowest: usize,
}

/// Paints the free stack, runs `work` without an interrupt, and looks at the stack below afterwards.
#[inline(never)]
fn measure<R>(work: impl FnOnce() -> R) -> (R, Cost) {
    let here = 0u32;
    let top = (black_box(&raw const here) as usize - 256) & !3;
    let bottom = &raw const MEASURED as usize + 64;
    let words = || (bottom..top).step_by(4).map(|at| at as *mut u32);
    masked(|| {
        // SAFETY: this part of the stack is free here, because this function calls nothing that needs as much as the
        // 256 bytes above.
        words().for_each(|at| unsafe { ptr::write_volatile(at, PAINT) });
        let start = cycles();
        let result = work();
        let took = cycles().wrapping_sub(start);
        // SAFETY: only reads.
        let read = |at: *mut u32| unsafe { ptr::read_volatile(at) };
        let used = words()
            .find(|&at| read(at) != PAINT)
            .unwrap_or(top as *mut u32);
        let is_left = |at: &*mut u32| read(*at) != PAINT && read(*at) != 0;
        let lowest = words().find(is_left).unwrap_or(top as *mut u32);
        let cost = Cost {
            // In the emulator, each instruction takes 4 ns, and the counter runs at 240 MHz.
            instructions: (u64::from(took) * 100 / 96) as u32,
            stack: top - used as usize,
            left: words().filter(is_left).count(),
            lowest: top - lowest as usize,
        };
        (result, cost)
    })
}

struct World {
    flash: Simulated,
    storage: Storage,
    pairing: Pairing,
    now: u64,
}

fn clear(_: &mut Storage, _: &mut Simulated) -> Result<(), Error<()>> {
    Ok(())
}

fn layout() -> Layout {
    let region = Region {
        start: 0,
        end: SIZE as u32,
    };
    Layout::new(region, SECTOR)
}

impl World {
    fn start_with(
        &mut self,
        share: &[u8],
        known: Option<PhoneId>,
        random: bool,
    ) -> Result<(), Refusal> {
        self.now += LONGEST_WAIT_MS;
        self.pairing.button(self.now);
        let phone = Candidate {
            connection: 1,
            known,
            taken: None,
            hello: &HELLO,
            welcome: &WELCOME,
            proof: share,
        };
        let record = CodeRecord::new(&RECORD).unwrap();
        let fill = |to: &mut [u8]| {
            to.copy_from_slice(&Y);
            random
        };
        let (storage, flash) = (&mut self.storage, &mut self.flash);
        self.pairing
            .start(storage, flash, &record, &phone, fill, self.now)
    }

    fn pieces(&mut self, pieces: usize) {
        for _ in 0..pieces {
            let answer = self.pairing.answer(1, self.now);
            assert!(matches!(answer, Ok(Answer::Again)));
        }
    }

    fn answer(&mut self) -> [u8; CODE_ANSWER] {
        self.pieces(3);
        self.now += ANSWER_MS;
        match self.pairing.answer(1, self.now) {
            Ok(Answer::Send(answer)) => answer,
            _ => panic!("no answer"),
        }
    }

    fn finish(
        &mut self,
        confirm: &[u8],
        keys: &mut Option<ConnectionKeys>,
    ) -> Result<Paired, Refusal> {
        let (storage, flash) = (&mut self.storage, &mut self.flash);
        self.pairing
            .finish(storage, flash, 1, confirm, &BOND, keys, self.now)
    }

    fn reset(&mut self) {
        let (storage, flash) = (&mut self.storage, &mut self.flash);
        self.pairing.reset(storage, flash, clear).unwrap();
    }
}

static FAILED: AtomicU32 = AtomicU32::new(0);

fn check(name: &str, is_right: bool) {
    println!("{} {name}", if is_right { "pass" } else { "FAIL" });
    FAILED.fetch_add(u32::from(!is_right), Relaxed);
}

/// Nothing may be left now.
fn is_clear(when: &str) {
    let count = search(when, false);
    check(when, count == 0);
}

fn main(cx: ThreadCx) -> ! {
    let mut flash = Simulated { fails: false };
    let mut storage = Storage::open(&mut flash, &layout()).unwrap();
    let pairing = Pairing::open(&mut storage, &mut flash, device(), 0, clear).unwrap();
    let mut w = World {
        flash,
        storage,
        pairing,
        now: 0,
    };
    is_clear("nothing is there at the start");
    costs(&mut w);
    is_clear("nothing is left after a right proof");
    comes_back(&mut w);
    is_clear("nothing is left after the phone came back");
    wrong_bytes(&mut w);
    is_clear("nothing is left after many wrong proofs");
    ways_to_end(&mut w);
    println!("a pairing holds {} bytes", size_of::<Pairing>());
    println!(
        "pairing-test: {}",
        if FAILED.load(Relaxed) == 0 {
            "ok"
        } else {
            "FAILED"
        }
    );
    loop {
        cx.sleep(Duration::from_millis(1000));
    }
}

fn show(name: &str, cost: &Cost) {
    println!(
        "cost of {name}: {} instructions, {} bytes of stack; {} words left, down to {} bytes",
        cost.instructions, cost.stack, cost.left, cost.lowest
    );
}

#[inline(never)]
fn costs(w: &mut World) {
    let (is_good, cost) = measure(|| CodeRecord::new(black_box(&RECORD)).is_some());
    show("reading the record", &cost);
    check("the record is good", is_good);
    let (started, cost) = measure(|| w.start_with(&SHARE, None, true));
    show("start", &cost);
    check("the share is taken", started.is_ok());
    // The search finds what is there.
    let count = search("", true);
    check("the search finds w0 and y while the proof runs", count == 2);
    for name in ["piece 1", "piece 2", "piece 3"] {
        let ((), cost) = measure(|| w.pieces(1));
        show(name, &cost);
        // What the frames of the callers leave, which have no secret, is near the top.
        check("the stack of this piece is cleared", cost.lowest < 512);
        if name != "piece 3" {
            let count = search(name, true);
            check("only w0 and y are there", count == 2);
        }
    }
    let count = search("before the answer", false);
    check("only the shared key is there", count == 1);
    w.now += ANSWER_MS;
    let (sent, cost) = measure(|| w.pairing.answer(1, w.now));
    show("the answer", &cost);
    check(
        "the answer is right",
        matches!(sent, Ok(Answer::Send(answer)) if answer == ANSWER),
    );
    let mut keys = None;
    let (paired, cost) = measure(|| w.finish(&CONFIRM, &mut keys));
    show("finish", &cost);
    check(
        "the phone is the owner",
        paired.is_ok_and(|p| p.role() == Role::Owner),
    );
    let count = search("while the phone is connected", false);
    check("only the two keys of the connection are there", count == 2);
    let is_right = keys.as_ref().is_some_and(|keys| keys.to_app() == &TO_APP);
    check("the key is right", is_right);
    // Not with `drop`, which would move them first, and that leaves a copy.
    keys = None;
    black_box(&keys);
}

impl World {
    fn known_begin(
        &mut self,
        known: &mut KnownPhones,
        proof: &mut KnownProof,
    ) -> Result<[u8; CONTINUE], Refusal> {
        let fill = |to: &mut [u8]| {
            to[..32].copy_from_slice(&NUMBER);
            to[32..].fill(1);
            true
        };
        let (storage, flash) = (&self.storage, &mut self.flash);
        proof.begin(known, storage, flash, &FIRST_MESSAGE, fill, self.now)
    }
}

/// In both files of values.
fn device() -> DeviceId {
    DeviceId::from_random(value("device")).unwrap()
}

/// The app of the owner lost the phone key. The label code is right, and the Bluetooth keys are the stored ones.
#[inline(never)]
fn keeps_the_owner(w: &mut World) {
    let owner = Some(PhoneId(value("phone_id")));
    let asked = w.start_with(&SHARE, owner, true);
    let is_refused = asked == Err(Refusal::OwnersPlace);
    check("the label code does not get the owner's place", is_refused);
    is_clear("nothing is left after that answer");
    // The same if Bluetooth only says that the address is that of the owner.
    w.pairing.button(w.now);
    let asked = w
        .pairing
        .check(&w.storage, &mut w.flash, None, Some(0), w.now);
    let is_refused = asked == Err(Refusal::OwnersPlace);
    check("nor does the address alone", is_refused);
    is_clear("nothing is left after that answer either");
    // The same if the program takes it for a new phone. Now the whole proof is right.
    w.start_with(&SHARE, None, true).unwrap();
    w.answer();
    let mut keys = None;
    let refused = w.finish(&CONFIRM, &mut keys).unwrap_err();
    let is_refused = refused == Refusal::OwnersPlace && keys.is_none();
    check("nor does it after a right proof", is_refused);
    is_clear("nothing is left after a right proof that was refused");
}

/// The phone that has just proved the label code comes back with the key from that, and gets new Bluetooth keys.
#[inline(never)]
fn comes_back(w: &mut World) {
    let mut phones = w.pairing.known_phones();
    let mut proof = KnownProof::new(&HELLO, &KNOWN_WELCOME);
    let (answer, cost) = measure(|| w.known_begin(&mut phones, &mut proof));
    show("the first step of a known phone", &cost);
    let is_right = answer.is_ok_and(|answer| answer == CONTINUE_MESSAGE);
    check("the device shows the key", is_right);
    is_clear("nothing is left after the first step");
    let (storage, flash) = (&w.storage, &mut w.flash);
    let (role, cost) = measure(|| {
        let proved = proof.finish(storage, flash, &SECOND_MESSAGE, w.now);
        proved.map(Proved::role)
    });
    show("the second step of a known phone", &cost);
    check("it is the owner again", role == Ok(Role::Owner));
    let count = search("while the phone is connected", false);
    check("only the two later keys are there", count == 2);
    let is_right = proof.proved().is_some_and(|p| p.to_app() == &KNOWN_TO_APP);
    check("the later key is right", is_right);

    for bond in [&NEW_BOND, &BOND] {
        let (storage, flash) = (&mut w.storage, &mut w.flash);
        let proved = proof.proved().unwrap();
        let (stored, cost) = measure(|| proved.replace_bond(storage, flash, Some(0), bond));
        show("new Bluetooth keys", &cost);
        check("they are stored", stored.is_ok());
        let count = search("after new Bluetooth keys", true);
        check("still only the two later keys are there", count == 2);
    }
    // Not with `drop`, as above.
    proof.end();
    black_box(&proof);
    is_clear("nothing is left after the end of the connection");
    keeps_the_owner(w);
    // The other way: the next connection has the same place.
    let mut phones = w.pairing.known_phones();
    proof = KnownProof::new(&HELLO, &KNOWN_WELCOME);
    w.known_begin(&mut phones, &mut proof).unwrap();
    let (storage, flash) = (&w.storage, &mut w.flash);
    let proved = proof.finish(storage, flash, &SECOND_MESSAGE, w.now);
    check("the phone comes back once more", proved.is_ok());
    let count = search("", true);
    check("the two later keys are there again", count == 2);
    proof = KnownProof::new(&HELLO, &KNOWN_WELCOME);
    black_box(&proof);
}

/// The least and the most instructions that something took.
struct Range(u32, u32);
impl Range {
    fn add(&mut self, cost: &Cost) {
        self.0 = self.0.min(cost.instructions);
        self.1 = self.1.max(cost.instructions);
    }
    fn check(&self, name: &str) {
        println!("{name}: {} to {} instructions", self.0, self.1);
        // The clock counts 0.96 for each instruction, so one more or less is only rounding. If each byte that is
        // right or wrong made a difference, all of them together would be far more.
        check("each wrong proof takes the same", self.1 - self.0 <= 1);
    }
}

/// Whether the instructions say which bytes of a proof were wrong, or how many.
#[inline(never)]
fn wrong_bytes(w: &mut World) {
    // First one wrong bit in each place, and then from 1 to 32 wrong bytes at the start.
    let wrong = |right: &[u8; 33], n: usize| {
        let mut wrong = *right;
        match n {
            0..32 => wrong[1 + n] ^= 1 << (n % 8),
            _ => wrong[1..][..n - 31].iter_mut().for_each(|b| *b ^= 0xFF),
        }
        wrong
    };
    let mut range = Range(u32::MAX, 0);
    for n in 0..64 {
        // New each time, because the device refuses the same random number twice in a row.
        let mut phones = w.pairing.known_phones();
        let mut proof = KnownProof::new(&HELLO, &KNOWN_WELCOME);
        w.known_begin(&mut phones, &mut proof).unwrap();
        let message = wrong(&SECOND_MESSAGE, n);
        let (storage, flash) = (&w.storage, &mut w.flash);
        let (refused, cost) = measure(|| proof.finish(storage, flash, &message, w.now).is_err());
        assert!(refused);
        range.add(&cost);
    }
    range.check("a wrong proof of a known phone");
    let mut range = Range(u32::MAX, 0);
    for n in 0..64 {
        w.start_with(&SHARE, None, true).unwrap();
        w.answer();
        let message = wrong(&CONFIRM, n);
        let (refused, cost) = measure(|| w.finish(&message, &mut None).is_err());
        assert!(refused);
        range.add(&cost);
    }
    range.check("a wrong last message of the label code");
}

/// As a program does it for Bluetooth. It clears what it got, in the place where it is.
#[inline(never)]
fn reads_the_phones(w: &mut World) {
    let mut found = [const { None }; PHONES];
    let is_read = read_phones(&w.storage, &mut w.flash, &mut found).is_ok();
    check("the program reads its phones", is_read);
    let count = search("", true);
    check("the keys of the phone are there", count == 3);
    let number = found.iter().flatten().count();
    for phone in &mut found {
        *phone = None;
    }
    black_box(&mut found);
    check("one phone is stored", number == 1);
}

#[inline(never)]
fn ways_to_end(w: &mut World) {
    // The device reads the stored phone when another one asks, and when it starts.
    let opened = Pairing::open(&mut w.storage, &mut w.flash, device(), w.now, clear).is_ok();
    check("the device starts with a stored phone", opened);
    is_clear("nothing is left of the stored phone after a start");
    reads_the_phones(w);
    is_clear("nothing is left of the stored phone after the program has read it");
    // The start began a wait, because of the wrong proofs before it.
    w.now += LONGEST_WAIT_MS;
    w.pairing.button(w.now);
    let asked = w.pairing.check(&w.storage, &mut w.flash, None, None, w.now);
    check("a second phone may start", asked.is_ok());
    is_clear("nothing is left of the stored phone after a question");
    check(
        "a second phone starts",
        w.start_with(&SHARE, None, true).is_ok(),
    );
    w.pairing.gone(1);
    is_clear("nothing is left of the stored phone after another start");
    let owner = PhoneId(value("phone_id"));
    let (storage, flash) = (&mut w.storage, &mut w.flash);
    let done = w.pairing.forget_others(storage, flash, &owner);
    check("the owner removes the others", done.is_ok());
    is_clear("nothing is left of the stored phone after that");
    w.reset();

    for (share, name) in [
        (&SHARE, "a wrong confirmation"),
        (&GUESS, "a guess without a number"),
        (&[CODE_SHARE; 66], "a share that is no point"),
    ] {
        w.start_with(share, None, true).unwrap();
        let answer = w.answer();
        check(
            "the answer has the same share and the ID of the device",
            answer[..66] == ANSWER[..66] && answer[98..] == ANSWER[98..],
        );
        check(name, w.finish(&[CODE_CONFIRM; 33], &mut None).is_err());
        is_clear("nothing is left after it");
    }
    for pieces in 0..=4 {
        w.start_with(&SHARE, None, true).unwrap();
        if pieces == 4 {
            w.answer();
        } else {
            w.pieces(pieces);
        }
        w.pairing.gone(1);
        println!("the connection ended after step {pieces}");
        is_clear("nothing is left after it");
    }
    w.start_with(&SHARE, None, true).unwrap();
    w.pieces(2);
    w.now += PROOF_MS;
    check("10 seconds are over", w.pairing.answer(1, w.now).is_err());
    is_clear("nothing is left after it");
    // The phone falls silent, and the program only says what time it is.
    for answered in [false, true] {
        w.start_with(&SHARE, None, true).unwrap();
        if answered {
            w.answer();
        } else {
            w.pieces(1);
        }
        // Long enough for a wait after wrong codes, too.
        w.now += LONGEST_WAIT_MS;
        // A question does not end the proof, so its secrets are still there.
        w.pairing.button(w.now);
        let asked = w.pairing.check(&w.storage, &mut w.flash, None, None, w.now);
        check("another phone may start", asked.is_ok());
        let count = search("", true);
        check("the secrets are still there", count > 0);
        check("no proof runs", w.pairing.tick(w.now).is_none());
        is_clear("nothing is left after the time alone");
    }

    w.start_with(&SHARE, None, true).unwrap();
    w.pieces(1);
    w.reset();
    is_clear("nothing is left after a reset in the middle");

    let failed = w.start_with(&SHARE, None, false);
    check("the random generator fails", failed == Err(Refusal::Failed));
    is_clear("nothing is left after it");

    w.flash.fails = true;
    let failed = w.start_with(&SHARE, None, true);
    check("the count is not written", failed == Err(Refusal::Failed));
    is_clear("nothing is left after it");
    w.flash.fails = false;
    w.start_with(&SHARE, None, true).unwrap();
    w.answer();
    w.flash.fails = true;
    let failed = w
        .finish(&CONFIRM, &mut None)
        .is_err_and(|e| e == Refusal::Failed);
    check("the phone is not stored", failed);
    is_clear("nothing is left after it");
    w.flash.fails = false;

    w.start_with(&SHARE, None, true).unwrap();
    w.pieces(1);
    let next = Pairing::open(&mut w.storage, &mut w.flash, device(), w.now, clear).unwrap();
    // SAFETY: a new one takes the place right after the search, and nothing uses the old one.
    unsafe { ptr::drop_in_place(&raw mut w.pairing) };
    is_clear("nothing is left after the pairing was dropped in the middle");
    // SAFETY: as above.
    unsafe { ptr::write(&raw mut w.pairing, next) };
}
