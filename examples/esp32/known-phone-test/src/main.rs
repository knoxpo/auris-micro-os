//! Does the proof of a known phone on the chip, with the fixed values of `crates/pairing`, and looks for
//! secrets that it left on the stack. Also measures how long it takes and how much stack.
//!
//! `scripts/emulator.sh known-phone-test 30 "known-phone: "`
//!
//! It changes no flash: the phones are in a small simulated one in memory.
#![no_std]
#![no_main]

use core::{
    hint::black_box,
    sync::atomic::{AtomicU32, Ordering::*},
};

use auris::{
    Deadline, Duration, MAX_THREADS, Mutex, Priority, Stack, Thread, ThreadCx, info, println,
};
use auris_boot::Flash;
use auris_chip_esp32::cpu::cycles;
use auris_pairing::*;
use auris_storage::{Area, Key, Layout, Owner, SYSTEM_OWNERS, Storage};
use sha2::block_api::compress256;

const VALUES: &str = include_str!("../../../../crates/pairing/tests/known_phone.txt");
const BOND: [u8; 40] = *b"These are the Bluetooth keys of a phone.";
const NEW_BOND: [u8; 40] = *b"And these are newer ones, also a secret.";

const SECTOR: usize = 1024;
const LAYOUT: Layout = Layout {
    settings: Area::new(0, 4, SECTOR as u32),
    pairing: Some(Area::new(4 * SECTOR as u32, 2, SECTOR as u32)),
};

struct Memory([u8; 6 * SECTOR]);

impl Flash for Memory {
    type Error = ();
    /// As the driver of the ESP32: through a buffer of 256 bytes, which goes deeper into the stack.
    #[inline(never)]
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), ()> {
        let mut words = [0u32; 64];
        for (part, from) in buf
            .chunks_mut(256)
            .zip(self.0[offset as usize..].chunks(256))
        {
            for (word, from) in words.iter_mut().zip(from[..part.len()].as_chunks().0) {
                *word = u32::from_le_bytes(*from);
            }
            for (to, word) in part.chunks_mut(4).zip(black_box(&words)) {
                to.copy_from_slice(&word.to_le_bytes());
            }
        }
        Ok(())
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), ()> {
        let to = self.0[offset as usize..].iter_mut();
        to.zip(data).for_each(|(to, from)| *to &= from);
        Ok(())
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), ()> {
        self.0[offset as usize..][..SECTOR].fill(0xFF);
        Ok(())
    }
}

/// Everything that may hold secrets, so that none of it is on the stack that is searched.
struct World {
    flash: Memory,
    storage: Option<Storage>,
    proof: KnownProof,
}

static WORLD: Mutex<Option<World>> = Mutex::new(None);

const STACK: usize = 16384;
static PROOF_STACK: Stack<STACK> = Stack::new();
static CHECK_STACK: Stack<40960> = Stack::new();
static PROOF: Thread = Thread::new("proof", Priority::new(10), &PROOF_STACK, proof);
static CHECK: Thread = Thread::new("check", Priority::new(5), &CHECK_STACK, check);

auris::app!(PROOF, CHECK);

/// What the first thread does next. It is 0 again when that is done.
static JOB: AtomicU32 = AtomicU32::new(0);
static CYCLES: AtomicU32 = AtomicU32::new(0);

fn value<const N: usize>(name: &str) -> [u8; N] {
    let line = |line: &'static str| line.strip_prefix(name)?.strip_prefix(' ');
    let hex = VALUES.lines().find_map(line).unwrap().as_bytes();
    let digit = |n: usize| (hex[n] as char).to_digit(16).unwrap() as u8;
    core::array::from_fn(|n| digit(2 * n) << 4 | digit(2 * n + 1))
}

/// The thread whose stack is searched. It never sees a secret itself.
fn proof(cx: ThreadCx) -> ! {
    let mut known = KnownPhones::new(DeviceId::from_random(value("device")).unwrap());
    loop {
        while JOB.load(Acquire) == 0 {
            cx.sleep(Duration::from_millis(1));
        }
        let mut world = WORLD.lock(&cx, Deadline::NEVER).unwrap();
        let world = world.as_mut().unwrap();
        let (flash, storage) = (&mut world.flash, world.storage.as_mut().unwrap());
        let start = match JOB.load(Relaxed) {
            1 => {
                let first: [u8; FIRST_PROVE] = value("first_prove");
                let number: [u8; 32] = value("device_number");
                let fill = |to: &mut [u8]| {
                    to[..32].copy_from_slice(&number);
                    to[32..].fill(1);
                    true
                };
                let start = cycles();
                let answer = world
                    .proof
                    .begin(&mut known, storage, flash, &first, fill, 0);
                let end = cycles();
                assert!(answer.unwrap() == value("continue"));
                end.wrapping_sub(start)
            }
            2 => {
                let second: [u8; SECOND_PROVE] = value("second_prove");
                let start = cycles();
                let proved = world.proof.finish(storage, flash, &second, 0);
                let end = cycles();
                assert!(proved.unwrap().role() == Role::Owner);
                end.wrapping_sub(start)
            }
            _ => {
                let proved = world.proof.proved().unwrap();
                let start = cycles();
                let stored = proved.replace_bond(storage, flash, Some(0), &NEW_BOND);
                let end = cycles();
                stored.unwrap();
                end.wrapping_sub(start)
            }
        };
        CYCLES.store(start, Relaxed);
        JOB.store(0, Release);
    }
}

/// The state of SHA-256 after the block with the key. It is as good as the key.
fn after_key(key: &[u8; 32], pad: u8) -> [u8; 32] {
    let mut state = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let block = core::array::from_fn(|n| key.get(n).unwrap_or(&0) ^ pad);
    compress256(&mut state, &[block]);
    core::array::from_fn(|n| state[n / 4].to_be_bytes()[n % 4])
}

/// How many places in this memory hold 8 bytes of a secret that follow each other, with the bytes of each word
/// in either order.
fn found(memory: *const u8, length: usize, secret: &[u8]) -> usize {
    let mut found = 0;
    for at in 0..=length - 8 {
        // SAFETY: it is inside the memory of a static that no thread changes now: the other one sleeps, and
        // the kernel only touches the part of its stack above.
        let there: [u8; 8] =
            core::array::from_fn(|n| unsafe { memory.add(at + n).read_volatile() });
        let mut turned = there;
        turned.chunks_mut(4).for_each(|word| word.reverse());
        let words = |bytes: [u8; 8]| secret.windows(8).step_by(4).any(|part| part == bytes);
        found += usize::from(words(there) || words(turned));
    }
    found
}

fn check(cx: ThreadCx) -> ! {
    let mut flash = Memory([0xFF; 6 * SECTOR]);
    let mut storage = Storage::open(&mut flash, &LAYOUT).unwrap();
    // The record of a phone, as the proof of the label code would store it.
    let key = Key::pairing(Owner::new(SYSTEM_OWNERS + 2, 1), 1, 89);
    let mut record = [Role::Owner as u8; 89];
    record[1..17].copy_from_slice(&value::<16>("phone"));
    record[17..49].copy_from_slice(&value::<32>("key"));
    record[49..].copy_from_slice(&BOND);
    storage.set(&mut flash, &key, &record).unwrap();
    let (hello, welcome): ([u8; 10], [u8; 11]) = (value("hello"), value("welcome"));
    *WORLD.lock(&cx, Deadline::NEVER).unwrap() = Some(World {
        flash,
        storage: Some(storage),
        proof: KnownProof::new(&hello, &welcome),
    });

    let key: [u8; 32] = value("key");
    let secrets: [(&str, [u8; 32]); 7] = [
        ("key", key),
        ("key with the inner pad", key.map(|b| b ^ 0x36)),
        ("key with the outer pad", key.map(|b| b ^ 0x5C)),
        ("inner state", after_key(&key, 0x36)),
        ("outer state", after_key(&key, 0x5C)),
        ("key to the app", value("to_app")),
        ("key to the device", value("to_device")),
    ];
    let mut left = 0;
    for (job, name) in [
        (1, "first step"),
        (2, "second step"),
        (3, "new Bluetooth keys"),
    ] {
        JOB.store(job, Release);
        while JOB.load(Acquire) != 0 {
            cx.sleep(Duration::from_millis(1));
        }
        println!("{name}: {} cycles", CYCLES.load(Relaxed));
        let stack = (&raw const PROOF_STACK).cast();
        for (what, secret) in &secrets {
            let places = found(stack, STACK, secret);
            if places > 0 {
                println!("{name}: {what} is left in {places} places");
            }
            left += places;
        }
        for bond in [BOND, NEW_BOND] {
            let places = found(stack, STACK, &bond);
            if places > 0 {
                println!("{name}: Bluetooth keys are left in {places} places");
            }
            left += places;
        }
    }
    let thread = (0..MAX_THREADS).filter_map(info);
    let used = thread.filter(|t| t.name == "proof").map(|t| t.stack_used);
    println!("stack: {} of {STACK}", used.max().unwrap());

    // The keys of the connection are where they belong, and gone when the connection ends.
    let place = (&raw const WORLD).cast();
    let length = size_of_val(&WORLD);
    let keys = |what: &str| {
        let places = [5, 6].map(|n| found(place, length, &secrets[n].1));
        println!("keys of the connection, {what}: {places:?}");
        places
    };
    let before = keys("while it is there");
    let mut world = WORLD.lock(&cx, Deadline::NEVER).unwrap();
    world.as_mut().unwrap().proof = KnownProof::new(&hello, &welcome);
    drop(world);
    let after = keys("after it");
    let good = left == 0 && before.iter().all(|&n| n > 0) && after == [0, 0];
    println!("known-phone: {}", if good { "ok" } else { "FAILED" });
    loop {
        cx.sleep(Duration::from_millis(1000));
    }
}
