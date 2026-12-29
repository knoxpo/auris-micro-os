//! Seals the messages of one connection between a device and an app, so that nobody between them can read
//! or change one, leave one out, or send one again. proposals/connect-sealing.md has the bytes and the reasons.
//!
//! **No outside expert has reviewed this code.** Until that has happened, do not rely on it. `auris-protocol`
//! seals every message with it after a right proof, as proposals/connect-pairing.md says under step 7.
//!
//! Each connection has one [`Sealing`]:
//!
//! 1. [`Sealing::new`] when the phone connects. It seals and opens nothing.
//! 2. [`Sealing::start`] after the proof, with two keys that are new for this connection.
//! 3. [`Sealing::seal`] for each message, and [`Sealing::open`] for each that has come, in their order.
//! 4. If one of them gives [`Ended`], disconnect. Both directions are over then. [`Sealing::end`] when the
//!    connection is over for another reason.
//!
//! **Leave a [`Sealing`] in its place** while it holds keys. When Rust moves a value, the old place keeps
//! a copy that nothing clears.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod ccm;
#[cfg(test)]
mod tests;

use core::hint::black_box;

use aes::{Aes128, cipher::KeyInit};
use zeroize::{Zeroize, ZeroizeOnDrop};

/// The longest message, as in the schema of the messages.
pub const MESSAGE_MAX: usize = 488;
/// What sealing adds: the counter in front, and the tag behind.
pub const ADDED: usize = COUNTER + TAG;
/// The longest sealed message.
pub const SEALED_MAX: usize = MESSAGE_MAX + ADDED;
/// The bytes of the counter, in front of the message.
pub const COUNTER: usize = 4;
/// The bytes of the tag, behind it.
pub const TAG: usize = 16;

/// One of the two ends of a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Device,
    App,
}

/// Where a message goes over Bluetooth. The numbers are the slots in proposals/connect-protocol.md, and part
/// of each nonce.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Characteristic {
    Request = 2,
    Reply = 3,
    Telemetry = 4,
}

impl Characteristic {
    /// Only this side sends there.
    const fn from(self) -> Side {
        match self {
            Self::Request => Side::App,
            Self::Reply | Self::Telemetry => Side::Device,
        }
    }
}

/// The connection has to end now. The keys are gone, so nothing is sealed or opened any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ended;

/// Why a message was not sealed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotSealed {
    /// It is empty, longer than [`MESSAGE_MAX`] or too long for `out`, or this side never sends there. That is a mistake of the
    /// program. Nothing was used up, and other messages can follow.
    Message,
    /// See [`Ended`]. Also if a counter has reached its end.
    Ended,
}

/// The two keys of one connection. **Both have to be new for each connection**, or messages can be read.
pub struct Keys<'a> {
    /// For what the app sends.
    pub from_app: &'a mut [u8; 16],
    /// For what the device sends.
    pub from_device: &'a mut [u8; 16],
}

/// The keys are equal, or one has only zeros, as after an earlier [`Sealing::start`]. Nothing has started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BadKeys;

/// Both directions of one connection. They start and end together, so after a wrong message nothing is sealed
/// any more either.
pub struct Sealing {
    sends: Direction,
    receives: Direction,
}

impl Default for Sealing {
    fn default() -> Self {
        Self::new()
    }
}

impl Sealing {
    /// Without keys. It seals and opens nothing.
    pub const fn new() -> Self {
        Self {
            sends: Direction::ENDED,
            receives: Direction::ENDED,
        }
    }

    /// Starts with the keys of a new connection. What was there before ends, also if the keys are refused.
    /// `keys` hold only zeros after that, so nobody starts with them a second time.
    pub fn start(&mut self, side: Side, keys: Keys<'_>) -> Result<(), BadKeys> {
        self.end();
        let good = leaving_nothing::<START, _>(|| {
            let bits = |key: &[u8; 16]| key.iter().fold(0, |all, byte| all | byte);
            let pairs = keys.from_app.iter().zip(&*keys.from_device);
            let different = pairs.fold(0, |all, (a, b)| all | (a ^ b));
            let good = bits(keys.from_app) != 0 && bits(keys.from_device) != 0 && different != 0;
            if good {
                let (own, other) = match side {
                    Side::App => (&*keys.from_app, &*keys.from_device),
                    Side::Device => (&*keys.from_device, &*keys.from_app),
                };
                self.sends.start(own);
                self.receives.start(other);
            }
            good
        });
        self.sends.from = side;
        self.receives.from = match side {
            Side::App => Side::Device,
            Side::Device => Side::App,
        };
        keys.from_app.zeroize();
        keys.from_device.zeroize();
        if good { Ok(()) } else { Err(BadKeys) }
    }

    /// Seals `message` into `out`, which needs [`ADDED`] bytes more, and gives the part of `out` to send. Every sealed message has to be sent,
    /// in this order, or the other side ends the connection.
    pub fn seal<'a>(
        &mut self,
        characteristic: Characteristic,
        message: &[u8],
        out: &'a mut [u8],
    ) -> Result<&'a [u8], NotSealed> {
        if self.is_ended() {
            return Err(NotSealed::Ended);
        }
        if characteristic.from() != self.sends.from || !(1..=MESSAGE_MAX).contains(&message.len()) {
            return Err(NotSealed::Message);
        }
        let Some(out) = out.get_mut(..message.len() + ADDED) else {
            return Err(NotSealed::Message);
        };
        out[COUNTER..][..message.len()].copy_from_slice(message);
        self.seal_in_place(characteristic, out)
    }

    /// The same for a message that is in its place already, so that there is no other copy of it. `out` is as long as
    /// the sealed message: [`COUNTER`] bytes that are overwritten, the message, and [`TAG`] bytes that are overwritten.
    /// If it ends, `out` holds only zeros.
    pub fn seal_in_place<'a>(
        &mut self,
        characteristic: Characteristic,
        out: &'a mut [u8],
    ) -> Result<&'a [u8], NotSealed> {
        if self.is_ended() {
            return Err(NotSealed::Ended);
        }
        let length = out.len().saturating_sub(ADDED);
        if characteristic.from() != self.sends.from || !(1..=MESSAGE_MAX).contains(&length) {
            return Err(NotSealed::Message);
        }
        if leaving_nothing::<MESSAGE, _>(|| self.sends.seal(characteristic, out)).is_none() {
            self.end();
            out.zeroize();
            return Err(NotSealed::Ended);
        }
        Ok(out)
    }

    /// Opens the whole message that has come in `characteristic`, in place, and gives its text. If anything is
    /// wrong with it, `sealed` holds only zeros, the keys of both directions are cleared, and the connection
    /// has to end.
    pub fn open<'a>(
        &mut self,
        characteristic: Characteristic,
        sealed: &'a mut [u8],
    ) -> Result<&'a [u8], Ended> {
        if leaving_nothing::<MESSAGE, _>(|| self.receives.open(characteristic, sealed)).is_none() {
            self.end();
            sealed.zeroize();
            return Err(Ended);
        }
        Ok(&sealed[COUNTER..sealed.len() - TAG])
    }

    /// Whether it has no keys, so that the connection has to end.
    pub fn is_ended(&self) -> bool {
        self.sends.aes.is_none()
    }

    /// Clears the keys of both directions. Dropping it does the same.
    pub fn end(&mut self) {
        self.sends.end();
        self.receives.end();
    }
}

/// The key and the counters for what one side sends.
struct Direction {
    aes: Option<Aes128>,
    from: Side,
    /// The counter of the next message, for each characteristic. 0 if all are used up.
    next: [u32; 3],
}

/// Without the feature `zeroize` of `aes`, the keys would stay in memory, and this does not build.
const _: fn() = || {
    fn is_cleared<T: ZeroizeOnDrop>() {}
    is_cleared::<Aes128>();
};

impl Direction {
    const ENDED: Self = Self {
        aes: None,
        from: Side::Device,
        next: [0; 3],
    };

    fn start(&mut self, key: &[u8; 16]) {
        self.aes = Some(Aes128::new(key.into()));
        self.next = [1; 3];
    }

    fn end(&mut self) {
        self.aes = None;
        self.next = [0; 3];
    }

    /// The nonce of the next message, or `None` if there is none left.
    fn nonce(&self, characteristic: Characteristic) -> Option<[u8; 13]> {
        let counter = self.next[characteristic as usize - 2];
        if counter == 0 || characteristic.from() != self.from {
            return None;
        }
        let mut nonce = [0; 13];
        nonce[0] = characteristic as u8;
        nonce[9..].copy_from_slice(&counter.to_le_bytes());
        Some(nonce)
    }

    /// The counter goes from its largest value to 0, which is never used.
    fn count(&mut self, characteristic: Characteristic) {
        let next = &mut self.next[characteristic as usize - 2];
        *next = next.wrapping_add(1);
    }

    /// The message is in `out`, with room before and after it.
    fn seal(&mut self, on: Characteristic, out: &mut [u8]) -> Option<()> {
        let nonce = self.nonce(on)?;
        // First, so that no fault below lets a nonce come twice.
        self.count(on);
        let (counter, rest) = out.split_first_chunk_mut::<COUNTER>()?;
        let (text, tag) = rest.split_last_chunk_mut::<TAG>()?;
        counter.copy_from_slice(&nonce[9..]);
        *tag = ccm::seal(self.aes.as_ref()?, &nonce, &[], text)?;
        Some(())
    }

    fn open(&mut self, on: Characteristic, sealed: &mut [u8]) -> Option<()> {
        let aes = self.aes.as_ref()?;
        let nonce = self.nonce(on)?;
        let (counter, rest) = sealed.split_first_chunk_mut::<COUNTER>()?;
        let (text, tag) = rest.split_last_chunk_mut::<TAG>()?;
        let fits = (1..=MESSAGE_MAX).contains(&text.len());
        if !fits || counter[..] != nonce[9..] || !ccm::open(aes, &nonce, &[], text, tag) {
            return None;
        }
        self.count(on);
        Some(())
    }
}

/// How many words of the stack are cleared after a start and after a message: the most that the work needs on
/// the ESP32, plus 256 bytes for the registers that an interrupt puts there. The example `seal-test` looks for
/// what is left. On other processors, nobody has measured it.
const START: usize = 1280 / 4;
const MESSAGE: usize = 1024 / 4;

/// Does `work`, and then clears the registers and `N` words of the stack that it used. The compiler and
/// interrupts leave secrets there that no name in Rust reaches.
///
/// **It reaches only the stack of its own thread.** If an interrupt switches to another thread during `work`, the
/// registers still hold values from the middle of the calculation, and calls there can write them to the stack
/// of that thread. They stay until it uses that place again. Only the kernel could prevent that.
fn leaving_nothing<const N: usize, T>(work: impl FnOnce() -> T) -> T {
    let result = below(work);
    // Before the stack, because an interrupt can put what is still in them there.
    let zero = black_box(0);
    clear_registers(8, zero, zero, zero, zero, zero);
    clear_below::<N>();
    result
}

/// Two calls deep, because the first bytes below [`leaving_nothing`] are not in what [`clear_below`] clears.
#[inline(never)]
fn below<T>(work: impl FnOnce() -> T) -> T {
    #[inline(never)]
    fn deeper<T>(work: impl FnOnce() -> T) -> T {
        work()
    }
    black_box(deeper(work))
}

/// The ESP32 has 64 registers, and a function uses 16 of them. Each call goes 8 further, and the values that it
/// hands over fill 6 of those 8. Its own address and the stack take the other two. So 8 calls inside each other
/// reach all. Without this, later functions and interrupts write old values from there to the stack.
#[inline(never)]
fn clear_registers(calls: u32, a: u32, b: u32, c: u32, d: u32, e: u32) -> u32 {
    if calls == 0 {
        return a | b | c | d | e;
    }
    // Something is left to do after the call, or the compiler makes a loop of it.
    black_box(clear_registers(calls - 1, a, b, c, d, e))
}

#[inline(never)]
fn clear_below<const N: usize>() {
    let mut used = [0u32; N];
    used.zeroize();
    black_box(&used);
}
