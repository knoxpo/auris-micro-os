//! Looks for the secrets of both proofs in the whole data RAM. The Bluetooth keys are not among them: the host needs
//! them for as long as it knows the phone, and the simulated phone has them too. [`BluetoothKey`] looks for one in a part
//! of the memory.

use core::{hint::black_box, ops::Range, ptr};

use auris::println;
use auris_seal::{Keys, Sealing, Side};

use super::values::{half, known, value};

/// No secret is ever in RAM as itself, because the search would find it there.
const MASK: u32 = 0x5AC3_96F1;
struct Secret {
    name: &'static str,
    /// Once as bytes, and once as the library keeps numbers: the lowest word first. A shorter one repeats itself.
    words: [[u32; 8]; 2],
}

const fn secret<const N: usize>(name: &'static str, bytes: [u8; N], skip: usize) -> Secret {
    let mut words = [[0; 8]; 2];
    let mut n = 0;
    while n < 8 {
        let at = skip + n * 4 % N;
        let four = [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
        words[0][n] = u32::from_le_bytes(four) ^ MASK;
        words[1][n] = u32::from_be_bytes(four) ^ MASK;
        n += 1;
    }
    Secret { name, words }
}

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

static SECRETS: [Secret; 21] = [
    secret("w0", value::<32>("w0"), 0),
    secret("y", value::<32>("y"), 0),
    secret("Z, x", value::<64>("z"), 0),
    secret("Z, y", value::<64>("z"), 32),
    secret("V, x", value::<64>("v"), 0),
    secret("V, y", value::<64>("v"), 32),
    secret("K_main", value::<32>("main"), 0),
    secret("K_confirmP", value::<64>("confirm_keys"), 0),
    secret("K_confirmV", value::<64>("confirm_keys"), 32),
    secret("K_shared", value::<32>("shared"), 0),
    secret("phone key", value::<32>("phone_key"), 0),
    secret("phone key with the inner pad", padded(0x36), 0),
    secret("phone key with the outer pad", padded(0x5C), 0),
    // AES works with the first half of these four. What it makes of them is in `ROUNDS`.
    secret("key to the app", half(value("to_app")), 0),
    secret("key to the device", half(value("to_device")), 0),
    secret("later key to the app", half(known("to_app")), 0),
    secret("later key to the device", half(known("to_device")), 0),
    secret("rest of the key to the app", rest(value("to_app")), 0),
    secret("rest of the key to the device", rest(value("to_device")), 0),
    secret("rest of the later key to the app", rest(known("to_app")), 0),
    secret(
        "rest of the later key to the device",
        rest(known("to_device")),
        0,
    ),
];

const fn rest(mut key: [u8; 32]) -> [u8; 16] {
    let mut n = 0;
    while n < 16 {
        key[n] = key[16 + n];
        n += 1;
    }
    half(key)
}

/// The keys for the messages: to the app and to the device, after the label code and for the known phone.
static KEYS: [[u32; 4]; 4] = [
    masked(half(value("to_app"))),
    masked(half(value("to_device"))),
    masked(half(known("to_app"))),
    masked(half(known("to_device"))),
];

const fn masked(key: [u8; 16]) -> [u32; 4] {
    let words = secret("", key, 0).words[0];
    [words[0], words[1], words[2], words[3]]
}

/// Starts the sealing with one of the two pairs, and leaves no copy of it behind.
pub fn start(sealing: &mut Sealing, side: Side, pair: usize) {
    #[inline(never)]
    fn work(sealing: &mut Sealing, side: Side, pair: usize) {
        let key = |n: usize| {
            let mut key = [0; 16];
            for (to, word) in key.chunks_exact_mut(4).zip(&KEYS[n]) {
                to.copy_from_slice(&(word ^ MASK).to_le_bytes());
            }
            key
        };
        let keys = Keys {
            from_app: &mut key(2 * pair + 1),
            from_device: &mut key(2 * pair),
        };
        sealing.start(side, keys).unwrap();
    }
    work(sealing, side, pair);
    clear_below();
}

#[inline(never)]
fn clear_below() {
    black_box(&mut [0u32; 512]);
}

/// The keys of all rounds of AES, as its library keeps them, for each of the two pairs. It has every bit twice, so a
/// word has only 16 random bits, and those that Bluetooth uses for its own AES are the same by accident now and then.
/// So [`search`] only counts two of them beside each other. A single one that is left does not show here. The example
/// `seal-test` looks for those.
static mut ROUNDS: [[u32; 200]; 2] = [[0; 200]; 2];
pub const PAIRS: [&str; 2] = ["the keys in AES", "the later keys in AES"];

/// Finds out how the library keeps the keys. Before anything else.
#[inline(never)]
pub fn prepare() {
    // SAFETY: only the thread of the phone uses it.
    let rounds = unsafe { &mut *(&raw mut ROUNDS) };
    for (pair, rounds) in rounds.iter_mut().enumerate() {
        let mut sealing = Sealing::new();
        start(&mut sealing, Side::Device, pair);
        const { assert!(size_of::<Sealing>() / 4 <= 200) };
        let words = ptr::from_ref(&sealing).cast::<u32>();
        for (n, to) in rounds.iter_mut().take(size_of::<Sealing>() / 4).enumerate() {
            // SAFETY: inside `sealing`, and nobody else changes it.
            let word = unsafe { ptr::read_volatile(words.add(n)) };
            // The others are counters and marks, or could be in memory by accident.
            if !word.to_le_bytes().contains(&0) {
                *to = word ^ MASK;
            }
        }
        sealing.end();
    }
}

/// The key that encrypts the connections of the phone, masked like the others.
pub struct BluetoothKey([u8; 16]);

impl BluetoothKey {
    pub fn new(mut key: [u8; 16]) -> Self {
        for (byte, mask) in key.iter_mut().zip(MASK.to_le_bytes().iter().cycle()) {
            *byte ^= mask;
        }
        Self(key)
    }

    /// How often it is in this part of the data RAM.
    #[inline(never)]
    pub fn places(&self, part: Range<usize>) -> usize {
        let mask = MASK.to_le_bytes();
        let is_at = |at: usize| {
            self.0.iter().enumerate().all(|(n, masked)| {
                // SAFETY: inside `part`, which is data RAM.
                let byte = unsafe { ptr::read_volatile((at + n) as *const u8) };
                byte == masked ^ mask[n % 4]
            })
        };
        (part.start..part.end - 15).filter(|&at| is_at(at)).count()
    }
}

/// All data RAM of the ESP32, with the memory of all threads, of interrupts and of the ROM.
pub const RAM: Range<usize> = 0x3FFA_E000..0x4000_0000;

/// What the search has found.
#[derive(PartialEq)]
pub struct Found {
    /// How many of the secrets, without those in AES.
    pub others: usize,
    /// Any of the keys in AES, for each pair.
    pub in_aes: [bool; 2],
}
pub const NOTHING: Found = Found {
    others: 0,
    in_aes: [false; 2],
};

/// Where the words of the secrets may be, by their lowest bits, so that the search is fast.
static mut FILTER: [u32; 512] = [0; 512];
fn place(masked: u32) -> (usize, u32) {
    let n = (masked ^ masked >> 14) as usize % (512 * 32);
    (n / 32, 1 << (n % 32))
}

/// Looks for each word of each secret at every address, in both orders of bytes, but not in the `flash`. A secret counts
/// if any word of it is there.
#[inline(never)]
pub fn search(when: &str, flash: Range<usize>) -> Found {
    let mut found = [0u8; SECRETS.len()];
    let mut in_aes = [0u16; 2];
    // SAFETY: only the thread of the phone uses it.
    let rounds = unsafe { &*(&raw const ROUNDS) };
    // SAFETY: only the thread of the phone uses it.
    let filter = unsafe { &mut *(&raw mut FILTER) };
    let words = SECRETS.iter().flat_map(|s| s.words.iter().flatten());
    for word in words.chain(rounds.iter().flatten().filter(|&&word| word != 0)) {
        let (at, bit) = place(*word);
        filter[at] |= bit;
    }
    let mut before = 0;
    // The word before, for each of the four places in a word.
    let mut last = [0; 4];
    for at in RAM.step_by(4) {
        // The first word after the flash can still start in it.
        if (flash.start..flash.end + 4).contains(&at) {
            before = 0;
            continue;
        }
        // SAFETY: all of this is data RAM, which can always be read.
        let word = unsafe { ptr::read_volatile(at as *const u32) };
        for shift in [0, 8, 16, 24] {
            let part = if shift == 0 {
                word
            } else {
                before >> shift | word << (32 - shift)
            };
            let part = part ^ MASK;
            let (n, bit) = place(part);
            if filter[n] & bit == 0 {
                last[shift as usize / 8] = 0;
                continue;
            }
            for (secret, found) in SECRETS.iter().zip(&mut found) {
                if secret.words.iter().flatten().any(|&word| word == part) {
                    *found = found.saturating_add(1);
                }
            }
            let last = core::mem::replace(&mut last[shift as usize / 8], part);
            for (rounds, found) in rounds.iter().zip(&mut in_aes) {
                let is_here =
                    part != 0 && last != 0 && rounds.windows(2).any(|w| w == [last, part]);
                *found += u16::from(is_here);
            }
        }
        before = word;
    }
    for (secret, n) in SECRETS.iter().zip(found).filter(|(_, n)| *n > 0) {
        println!("  {when}: {n} words of {}", secret.name);
    }
    for (name, n) in PAIRS.iter().zip(in_aes).filter(|(_, n)| *n > 0) {
        println!("  {when}: {n} places with {name}");
    }
    Found {
        others: found.iter().filter(|&&n| n > 0).count(),
        in_aes: in_aes.map(|n| n > 0),
    }
}
