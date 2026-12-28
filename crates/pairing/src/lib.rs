//! The rules of pairing: when a new phone may try the label code, how often, and which phones the
//! device knows. It knows neither Bluetooth nor a chip. proposals/connect-pairing.md has the reasons.
//!
//! **It does not check the code itself.** That is step 4 of the proposal, and not in this
//! package yet. It gets a [`Try`] and gives back a [`Proof`] or nothing, and without a proof
//! [`Pairing::finish`] refuses every phone.
//!
//! For a new phone, in this order:
//!
//! 1. [`Pairing::button`] when somebody presses the button.
//! 2. [`Pairing::check`] when a phone wants to start, so that it hears a no before the person types.
//! 3. [`Pairing::start`] when the share of the phone has come, and **before anything looks at it**. The
//!    answer to it already shows whether the code was right, so the try is in flash before.
//! 4. [`Pairing::finish`] with the result. A phone gets its role only from there.
//!
//! A phone that comes back needs none of that. It shows its stored key, with [`KnownProof`].
//!
//! All times are in milliseconds since the start of the device. Use one [`Pairing`] beside the one
//! [`Storage`], in the same thread.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod known;
mod label;
mod records;

use auris_boot::Flash;
use auris_storage::{Error, Kind, Storage};

pub use known::{
    CONTINUE, FIRST, FIRST_PROVE, KnownPhones, KnownProof, Proved, SECOND, SECOND_PROVE,
};
pub use label::{DeviceId, LabelCode};
pub use records::{NAME_MAX, PHONES, Phone, PhoneId, Role, name, phones, set_name};
use records::{Place, count, erase_mark, is_resetting, mark_reset, places, set_count};

/// How long pairing is open after the button.
pub const OPEN_MS: u64 = 60_000;
/// How long a proof may take, from the share of the phone to its last message.
pub const PROOF_MS: u64 = 10_000;
/// Tries for each press of the button.
pub const TRIES: u8 = 3;
/// After so many wrong codes in a row, the device waits.
pub const WRONG_IN_A_ROW: u8 = 10;
/// The first wait. Each further wrong code doubles it.
pub const FIRST_WAIT_MS: u64 = 60_000;
/// The longest wait. With it, a year has room for about 105,000 tries, and only if somebody presses the button
/// all year.
pub const LONGEST_WAIT_MS: u64 = 5 * 60_000;

/// The wait after this many wrong codes in a row.
fn wait(count: u8) -> u64 {
    match count.checked_sub(WRONG_IN_A_ROW) {
        None => 0,
        Some(more) => (FIRST_WAIT_MS << more.min(16)).min(LONGEST_WAIT_MS),
    }
}

/// Why a phone may not go on. The names are those of the reasons in `crates/protocol`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Nobody pressed the button in the last 60 seconds, or its tries are used up.
    Closed,
    /// Too many wrong codes.
    Blocked { wait_ms: u32 },
    /// Another phone is at its proof. After this time, its place is free at the latest.
    Busy { wait_ms: u32 },
    /// The device knows [`PHONES`] phones already, or this phone is not the owner. Or it wants the place of the
    /// owner with Bluetooth keys that came from [`Proved::replace_bond`].
    NotAllowed,
    /// The proof failed, for whatever reason, or it came too late.
    NotProved,
    /// Flash does not work, or what it holds is damaged, so the device cannot count tries or does not
    /// know whether it has an owner. Or a factory reset is not finished.
    Failed,
}

/// Shows that a phone knows the label code, with what the device keeps of it. **Only the code that
/// checks the label code may make one**, and only from the messages of the [`Try`] that it is for.
/// That code does not exist yet.
pub struct Proof {
    /// Both sides calculate it and the key from the shared key of the proof.
    pub id: PhoneId,
    pub key: [u8; 32],
    /// The Bluetooth keys and address of the phone: `to_bytes` of the key that `auris::bluetooth` gives.
    /// They are in the same record as the rest, so no phone is ever known to one part and not to the other.
    pub bond: [u8; 40],
}

/// One try that is counted in flash. Only with it may anything look at the share of the phone.
#[derive(Debug)]
#[must_use = "the try is counted, and other phones wait for its end"]
pub struct Try {
    number: u32,
    known: Option<PhoneId>,
}

/// The one proof that runs.
struct Running {
    number: u32,
    connection: u32,
    until: u64,
}

pub struct Pairing {
    open_until: u64,
    /// For this press of the button.
    tries: u8,
    blocked_until: u64,
    running: Option<Running>,
    /// Of the last try.
    number: u32,
}

impl Pairing {
    /// Call it once at each start. Pairing is closed then, and a wait begins again, because no clock
    /// goes on while the device is off.
    ///
    /// If the power went during a factory reset, this finishes it, and `clear` is as in
    /// [`Pairing::reset`]. In a profile without a place for pairing keys, it returns
    /// [`Error::NoPairing`].
    pub fn open<F: Flash>(
        storage: &mut Storage,
        flash: &mut F,
        now_ms: u64,
        clear: impl FnOnce(&mut Storage, &mut F) -> Result<(), Error<F::Error>>,
    ) -> Result<Self, Error<F::Error>> {
        places(storage, flash)?;
        let mut pairing = Self {
            open_until: 0,
            tries: 0,
            // A read that fails now may work later, and must not save anyone the wait.
            blocked_until: now_ms + count(storage, flash).map_or(LONGEST_WAIT_MS, wait),
            running: None,
            number: 0,
        };
        if is_resetting(storage, flash)? {
            pairing.reset(storage, flash, clear)?;
        }
        Ok(pairing)
    }

    /// Somebody pressed the button, so new phones may pair for 60 seconds.
    pub fn button(&mut self, now_ms: u64) {
        self.open_until = now_ms + OPEN_MS;
        self.tries = TRIES;
    }

    /// Whether a new phone may pair now, for the light and for Bluetooth. The device may still have
    /// to wait after wrong codes.
    pub fn is_open(&self, now_ms: u64) -> bool {
        now_ms < self.open_until && self.tries > 0
    }

    /// Whether a phone may try the code now. Changes nothing, and counts nothing.
    ///
    /// `known` is the phone whose stored Bluetooth keys this connection uses, if there is one. That is the
    /// one in [`phones`] at the place that `known` of `auris::bluetooth` names. If
    /// its app was installed again, it keeps its place and its role. An address alone is not enough
    /// for that, because anyone can claim one.
    pub fn check<F: Flash>(
        &self,
        storage: &Storage,
        flash: &mut F,
        known: Option<PhoneId>,
        now_ms: u64,
    ) -> Result<(), Refusal> {
        let left = |until: u64| until.saturating_sub(now_ms) as u32;
        if !self.is_open(now_ms) {
            return Err(Refusal::Closed);
        }
        // A reset that failed goes on at the next start, and would erase a phone that came meanwhile.
        if count(storage, flash).is_err() || is_resetting(storage, flash).unwrap_or(true) {
            return Err(Refusal::Failed);
        }
        if left(self.blocked_until) > 0 {
            let wait_ms = left(self.blocked_until);
            return Err(Refusal::Blocked { wait_ms });
        }
        if let Some(wait_ms) = self.running.as_ref().map(|r| left(r.until))
            && wait_ms > 0
        {
            return Err(Refusal::Busy { wait_ms });
        }
        place_for(storage, flash, known).map(|_| ())
    }

    /// Counts one try, and returns once it is in flash. Refuses as [`Pairing::check`] does, and also
    /// if the count could not be written. **Look at the share of the phone only after this.**
    ///
    /// `connection` is a number that no other connection since the start had.
    pub fn start<F: Flash>(
        &mut self,
        storage: &mut Storage,
        flash: &mut F,
        connection: u32,
        known: Option<PhoneId>,
        now_ms: u64,
    ) -> Result<Try, Refusal> {
        self.check(storage, flash, known, now_ms)?;
        let failed = |_| Refusal::Failed;
        let count = count(storage, flash).map_err(failed)?.saturating_add(1);
        set_count(storage, flash, count).map_err(failed)?;
        self.tries -= 1;
        self.blocked_until = now_ms + wait(count);
        self.number = self.number.wrapping_add(1);
        self.running = Some(Running {
            number: self.number,
            connection,
            until: now_ms + PROOF_MS,
        });
        let number = self.number;
        Ok(Try { number, known })
    }

    /// Ends a try. Without a proof, or if it comes too late, the phone gets
    /// [`Refusal::NotProved`], and the try stays counted.
    ///
    /// With one, the phone is in flash with its role when this returns, and the count is 0. Pairing
    /// is closed again. The first phone becomes the owner.
    pub fn finish<F: Flash>(
        &mut self,
        storage: &mut Storage,
        flash: &mut F,
        of: Try,
        proof: Option<Proof>,
        now_ms: u64,
    ) -> Result<Role, Refusal> {
        let running = self.running.take_if(|r| r.number == of.number);
        let in_time = running.is_some_and(|r| now_ms < r.until);
        let Some(Proof { id, key, bond }) = proof.filter(|_| in_time) else {
            return Err(Refusal::NotProved);
        };
        let (place, role) = place_for(storage, flash, of.known)?;
        let phone = Phone {
            role,
            id,
            key,
            bond,
        };
        phone
            .store(storage, flash, place)
            .map_err(|_| Refusal::Failed)?;
        self.open_until = 0;
        self.blocked_until = 0;
        // The phone is paired, also if this fails. Then only the next wait comes sooner.
        let _ = set_count(storage, flash, 0);
        Ok(role)
    }

    /// A connection has ended. If its proof was not finished, the try stays counted, and the next
    /// phone may start.
    pub fn gone(&mut self, connection: u32) {
        self.running.take_if(|r| r.connection == connection);
    }

    /// Erases all phones but the owner, who asks for it. End their connections afterwards, and
    /// answer the owner last. After an error or a power cut some may be left, so the owner can ask
    /// again. Pairing is closed, also for a phone in the middle of its proof.
    pub fn forget_others<F: Flash>(
        &mut self,
        storage: &mut Storage,
        flash: &mut F,
        owner: &PhoneId,
    ) -> Result<(), Refusal> {
        let failed = |_| Refusal::Failed;
        let places = places(storage, flash).map_err(failed)?;
        let is_owner = |place: &Place| matches!(place, Place::Taken(phone) if phone.role == Role::Owner && phone.id == *owner);
        if !places.iter().any(is_owner) {
            return Err(Refusal::NotAllowed);
        }
        self.close();
        for (number, place) in places.iter().enumerate() {
            if !is_owner(place) {
                records::forget(storage, flash, number).map_err(failed)?;
            }
        }
        Ok(())
    }

    /// The factory reset. End all connections first, call this only when somebody at the device
    /// asks for it, and restart afterwards. `clear` removes the settings of the product with
    /// `clear_owner`, and not with `clear`, which would also remove the count of tries. It may run
    /// again after a power cut.
    ///
    /// Its first write says that a reset runs. From then on, [`Pairing::open`] finishes it after a
    /// power cut. The count of tries stays, and a wait goes on. If the settings are damaged, it still
    /// erases the phones, and then returns the error.
    pub fn reset<F: Flash>(
        &mut self,
        storage: &mut Storage,
        flash: &mut F,
        clear: impl FnOnce(&mut Storage, &mut F) -> Result<(), Error<F::Error>>,
    ) -> Result<(), Error<F::Error>> {
        self.close();
        let marked = mark_reset(storage, flash);
        storage.clear(flash, Kind::Pairing)?;
        clear(storage, flash)?;
        marked?;
        erase_mark(storage, flash)
    }

    fn close(&mut self) {
        self.open_until = 0;
        self.running = None;
    }
}

/// Where a phone would be stored, and the role that it would get.
fn place_for<F: Flash>(
    storage: &Storage,
    flash: &mut F,
    known: Option<PhoneId>,
) -> Result<(usize, Role), Refusal> {
    let places = places(storage, flash).map_err(|_| Refusal::Failed)?;
    let taken = || {
        places
            .iter()
            .enumerate()
            .filter_map(|(n, p)| Some((n, p.phone()?)))
    };
    if let Some((n, phone)) = taken().find(|(_, phone)| Some(phone.id) == known) {
        // These Bluetooth keys may be those of a relay, so they do not give anyone the place of the owner.
        if phone.role == Role::Owner
            && records::is_replaced(storage, flash, n).map_err(|_| Refusal::Failed)?
        {
            return Err(Refusal::NotAllowed);
        }
        return Ok((n, phone.role));
    }
    let role = if taken().any(|(_, phone)| phone.role == Role::Owner) {
        Role::User
    } else if storage.has_lost(Kind::Pairing) || places.iter().any(|p| matches!(p, Place::Damaged))
    {
        // The owner may be what is damaged. Nobody else takes over without a factory reset.
        return Err(Refusal::Failed);
    } else {
        Role::Owner
    };
    let free = places.iter().position(|p| matches!(p, Place::Free));
    Ok((free.ok_or(Refusal::NotAllowed)?, role))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_doubles_up_to_the_longest() {
        for count in 0..WRONG_IN_A_ROW {
            assert_eq!(wait(count), 0);
        }
        assert_eq!([10, 11, 12].map(wait), [60_000, 120_000, 240_000]);
        for count in 13..=u8::MAX {
            assert_eq!(wait(count), LONGEST_WAIT_MS);
        }
        // `wait` in the protocol is a `u32`.
        assert!(LONGEST_WAIT_MS <= u32::MAX.into());
    }
}
