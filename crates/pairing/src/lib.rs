//! The rules of pairing: when a new phone may try the label code, how often, and which phones the
//! device knows. It knows neither Bluetooth nor a chip. proposals/connect-pairing.md has the reasons.
//!
//! It also checks the code, with SPAKE2+ of RFC 9383. **No outside expert has reviewed that check**, so do not
//! rely on it before somebody has. It never has the code itself, only a [`CodeRecord`].
//!
//! For a new phone, in this order:
//!
//! 1. [`Pairing::button`] when somebody presses the button.
//! 2. [`Pairing::check`] when a phone wants to start, so that it hears a no before the person types. The answer
//!    is [`CodeRecord::first_answer`].
//! 3. [`Pairing::start`] when the share of the phone has come. It counts the try in flash before anything looks
//!    at the share, because the answer to it already shows whether the code was right.
//! 4. [`Pairing::answer`] again and again, with time for Bluetooth in between, until it gives the answer.
//! 5. [`Pairing::finish`] when the last message of the phone has come. **Only from there** a phone gets its role
//!    and its keys.
//! 6. [`Pairing::gone`] when a connection ends, at any time. That clears the secrets of its proof.
//! 7. [`Pairing::tick`] when the time is over that it gave last. Nothing here runs by itself: if a phone falls
//!    silent and the program calls nothing, the secrets stay in memory after the 10 seconds.
//!
//! What a failure says:
//!
//! - Once step 3 has returned `Ok`, the try is counted, whatever comes next. If it refuses, nothing has looked at
//!   the share.
//! - A wrong code and a bad share show only at step 5, as [`Refusal::NotProved`]. Step 4 looks the same as for a
//!   right code.
//! - A proof that takes too long gives [`Refusal::NotProved`] at step 4 or 5, whichever comes first.
//! - [`Refusal::NotAllowed`] at step 5 means that the proof was right, but that the device does not store this phone.
//!   Either its Bluetooth address belongs to another known phone, or the last free place is gone.
//! - [`Refusal::OwnersPlace`] at step 5 means the same, and the address is that of the owner. Mostly it comes at step 2,
//!   before the person types, if the program passes on what Bluetooth knows about the address.
//! - [`Refusal::Failed`] at step 5 means that the proof was right, but that flash reported an error while the phone
//!   was stored. It has no role in this connection. As after a power cut, it may still be in flash.
//!
//! **The app has to store its key before step 5.** The answer of step 4 has the ID of the device, and the proof covers it.
//! With both, the app comes back if the connection breaks before it hears that it is paired, or after
//! [`Refusal::Failed`]. An app that has not stored them leaves an owner that nobody can use, because the label code does not
//! give the place again. Only a factory reset helps then.
//!
//! A phone that comes back needs none of that. It shows its stored key, with [`KnownProof`]. **Only that key keeps the
//! role of the owner.** The label code makes an owner only if there is none.
//!
//! All times are in milliseconds since the start of the device. Use one [`Pairing`] beside the one
//! [`Storage`], in the same thread.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod code;
mod factory;
mod known;
mod label;
mod records;
mod secret;
mod spake;

use auris_boot::Flash;
use auris_storage::{Error, Kind, Storage};

pub use code::{
    Answer, CODE_ANSWER, CODE_BEGIN, CODE_CONFIRM, CODE_FIRST_ANSWER, CODE_RECORD, CODE_SHARE,
    Candidate, CodeRecord, ConnectionKeys,
};
pub use factory::{FACTORY_DATA, factory_data, from_factory_data, read_factory_data};
pub use known::{
    CONTINUE, FIRST, FIRST_PROVE, KnownPhones, KnownProof, Proved, SECOND, SECOND_PROVE,
};
pub use label::{DeviceId, LabelCode};
pub use records::{
    Known, NAME_MAX, PHONES, Phone, PhoneId, Role, name, read_known, read_phones, set_name,
};
use records::{Place, count, erase_mark, is_resetting, mark_reset, places, set_count};
use secret::apart;
use spake::Verifier;

/// How long pairing is open after the button.
pub const OPEN_MS: u64 = 60_000;
/// How long a proof may take, from the share of the phone to its last message.
pub const PROOF_MS: u64 = 10_000;
/// The answer to the share of the phone leaves after this time, or a multiple of it if the calculation takes
/// longer. So it hides most of how long that took.
pub const ANSWER_MS: u64 = 500;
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
    /// The device knows [`PHONES`] phones already, or this phone is not the owner. Or its Bluetooth address belongs to
    /// another known phone, which is not the owner.
    NotAllowed,
    /// The phone tried the label code, but its Bluetooth keys or its address are those in the record of the owner. Only
    /// the phone key keeps that place. So the app proves that key, with [`KnownProof`]. **If it was the owner and has lost
    /// the key, only a factory reset helps.** The record of the owner stays as it is.
    ///
    /// **It does not say that this phone was ever the owner.** A relay may have put the address of somebody else into that
    /// record: [`Proved::replace_bond`]. If the phone of the owner still works, it gets new Bluetooth keys, and the
    /// address is free again without a reset. The app should say both, and that a reset removes the owner.
    OwnersPlace,
    /// The proof failed, for whatever reason, or it came too late.
    NotProved,
    /// Flash does not work, or what it holds is damaged, so the device cannot count tries or does not
    /// know whether it has an owner. Or a factory reset is not finished.
    Failed,
}

/// A phone that has proved the label code, and that is in flash now. Only [`Pairing::finish`] makes one.
///
/// ```compile_fail,E0451
/// use auris_pairing::{PhoneId, Paired, Role};
/// let (id, role) = (PhoneId([1; 16]), Role::Owner);
/// let paired = Paired { id, role, replaced: None };
/// ```
#[derive(Debug)]
#[must_use]
pub struct Paired {
    id: PhoneId,
    role: Role,
    replaced: Option<PhoneId>,
}

impl Paired {
    /// The app calculates the same one, and names it when it comes back.
    pub fn id(&self) -> PhoneId {
        self.id
    }

    pub fn role(&self) -> Role {
        self.role
    }

    /// The phone whose place this one took. It is always a user. The device does not know it any more. **If it is still
    /// connected, end that connection now**: its [`Proved`] stays as it was.
    pub fn replaced(&self) -> Option<PhoneId> {
        self.replaced
    }
}

/// The one proof that runs.
struct Running {
    connection: u32,
    known: Option<PhoneId>,
    since: u64,
    until: u64,
    /// When the answer leaves. Known once it is calculated.
    answer_at: Option<u64>,
}

pub struct Pairing {
    /// The only one for both proofs: [`Pairing::known_phones`].
    device: DeviceId,
    open_until: u64,
    /// For this press of the button.
    tries: u8,
    blocked_until: u64,
    running: Option<Running>,
    /// Its secrets. There are none while no proof runs.
    verifier: Verifier,
}

impl Pairing {
    /// Call it once at each start. Pairing is closed then, and a wait begins again, because no clock
    /// goes on while the device is off.
    ///
    /// `device` is the ID of this device. The proof of the label code covers it and sends it to the phone.
    ///
    /// If the power went during a factory reset, this finishes it, and `clear` is as in
    /// [`Pairing::reset`]. In a profile without a place for pairing keys, it returns
    /// [`Error::NoPairing`].
    pub fn open<F: Flash>(
        storage: &mut Storage,
        flash: &mut F,
        device: DeviceId,
        now_ms: u64,
        clear: impl FnOnce(&mut Storage, &mut F) -> Result<(), Error<F::Error>>,
    ) -> Result<Self, Error<F::Error>> {
        // It reads the keys of the phones that are there.
        apart(|| places(storage, flash).map(|_| ()))?;
        let mut pairing = Self {
            device,
            open_until: 0,
            tries: 0,
            // A read that fails now may work later, and must not save anyone the wait.
            blocked_until: now_ms + count(storage, flash).map_or(LONGEST_WAIT_MS, wait),
            running: None,
            verifier: Verifier::new(),
        };
        if is_resetting(storage, flash)? {
            pairing.reset(storage, flash, clear)?;
        }
        Ok(pairing)
    }

    /// For the proofs of the phones that come back, with the same device ID that new phones get. If the two differed, no
    /// phone could come back.
    pub fn known_phones(&self) -> KnownPhones {
        KnownPhones::new(self.device)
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
    /// one in [`read_phones`] at the place that `known` of `auris::bluetooth` names. If the app of a
    /// user was installed again, it keeps its place. An address alone is not enough
    /// for that, because anyone can claim one. For the owner, this is [`Refusal::OwnersPlace`].
    ///
    /// `taken` is the place of a known phone that has the same address, if this connection does **not** use its keys. The
    /// reason `Taken` of `auris::bluetooth` names it. Such a phone gets no place, so it hears that here and not only
    /// at the end: [`Refusal::OwnersPlace`] for the address of the owner, also if the list is full, and otherwise
    /// [`Refusal::NotAllowed`]. Without `taken`, a full list is always [`Refusal::NotAllowed`], because nothing here
    /// knows the address yet. A phone hears this without the label code, but only while pairing is open.
    ///
    /// The reason: **those Bluetooth keys are not always those of the person's own phone.** Somebody who relayed
    /// everything when it paired has given the device his own. With the label code, he could take over from the owner.
    /// He can still take the place of a user like that, and stays a user. "What a relay can still do" in
    /// proposals/connect-pairing.md has more.
    pub fn check<F: Flash>(
        &self,
        storage: &Storage,
        flash: &mut F,
        known: Option<PhoneId>,
        taken: Option<usize>,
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
        // It reads the keys of the phones that are there.
        apart(|| place_for(storage, flash, known, taken, None).map(|_| ()))
    }

    /// The share of a phone has come. Counts one try, and returns once it is in flash. Refuses as
    /// [`Pairing::check`] does, and also if there are no random numbers or the count could not be written. A refusal
    /// says nothing about the share, because nothing has looked at it.
    ///
    /// `fill` fills all bytes with random numbers that nobody can guess, and says whether that worked.
    ///
    /// Then call [`Pairing::answer`].
    pub fn start<F: Flash>(
        &mut self,
        storage: &mut Storage,
        flash: &mut F,
        record: &CodeRecord,
        phone: &Candidate,
        fill: impl FnMut(&mut [u8]) -> bool,
        now_ms: u64,
    ) -> Result<(), Refusal> {
        self.check(storage, flash, phone.known, phone.taken, now_ms)?;
        // One that took too long may still be there.
        self.end();
        if !self.verifier.random(fill) {
            return Err(Refusal::Failed);
        }
        let counted = count(storage, flash).and_then(|count| {
            let count = count.saturating_add(1);
            set_count(storage, flash, count).map(|()| count)
        });
        let Ok(count) = counted else {
            self.end();
            return Err(Refusal::Failed);
        };
        self.tries -= 1;
        self.blocked_until = now_ms + wait(count);
        self.running = Some(Running {
            connection: phone.connection,
            known: phone.known,
            since: now_ms,
            until: now_ms + PROOF_MS,
            answer_at: None,
        });
        // Only now, when the try is in flash.
        let transcript = record.transcript(phone.hello, phone.welcome, self.device);
        let share = code::after(CODE_SHARE, phone.proof);
        self.verifier.begin(record.secrets(), transcript, share);
        Ok(())
    }

    /// Calculates one of three pieces of the answer to the share, or gives it when its time has come. It looks
    /// the same for a right code, a wrong one and a share that is none. The answer has the ID of the device in each case.
    ///
    /// [`Refusal::NotProved`] if no proof of this connection waits for an answer, or if it took too long. Then end
    /// the connection.
    pub fn answer(&mut self, connection: u32, now_ms: u64) -> Result<Answer, Refusal> {
        self.end_if_late(now_ms);
        let running = self.running.as_mut();
        let Some(running) = running.filter(|r| r.connection == connection) else {
            return Err(Refusal::NotProved);
        };
        if self.verifier.calculate() {
            return Ok(Answer::Again);
        }
        let at = *running.answer_at.get_or_insert_with(|| {
            let steps = (now_ms - running.since).div_ceil(ANSWER_MS).max(1);
            running.since + steps * ANSWER_MS
        });
        if now_ms < at {
            let ms = (at - now_ms) as u32;
            return Ok(Answer::Wait { ms });
        }
        let (share, confirm) = self.verifier.answer().ok_or(Refusal::NotProved)?;
        let mut answer = [CODE_SHARE; CODE_ANSWER];
        let (first, rest) = answer[1..].split_at_mut(share.len());
        let (second, last) = rest.split_at_mut(confirm.len());
        first.copy_from_slice(share);
        second.copy_from_slice(confirm);
        last.copy_from_slice(&self.device.bytes());
        Ok(Answer::Send(answer))
    }

    /// The last message of the phone has come, and ends its proof. `proof` is the one in its `Prove` that begins
    /// with [`CODE_CONFIRM`]. If it is wrong, or too early, or too late, the phone gets [`Refusal::NotProved`], and
    /// the try stays counted.
    ///
    /// If it is right, the phone is in flash with its role when this returns, and the count is 0. Pairing is closed
    /// again. The first phone becomes the owner. [`Refusal::Failed`] means that the proof was right, but that flash
    /// reported an error while the phone was stored. [`Refusal::NotAllowed`] and [`Refusal::OwnersPlace`] mean that the
    /// proof was right, but that the device does not store this phone, for one of the reasons at the top of this package.
    ///
    /// **If this phone took the place of a known one, end the connection of that one**, if it has one:
    /// [`Paired::replaced`]. After [`Refusal::Failed`], end it too. The new phone may be in flash in its place then.
    ///
    /// `bond` has the Bluetooth keys and address of the phone: `to_bytes` of the key that `auris::bluetooth`
    /// gives. **It has to come from this connection.** They are in the same record as the rest, so no phone is ever
    /// known to one part and not to the other. If another known phone has this address, this one is refused, as in
    /// [`Proved::replace_bond`]. Otherwise that phone could never get new Bluetooth keys again.
    ///
    /// `keys` gets the keys of this connection, and nothing after an error. They are written there directly, because
    /// each move of them would leave a copy in memory. So leave them there, and write `None` there when the
    /// connection ends. `drop` would move them.
    #[allow(
        clippy::too_many_arguments,
        reason = "each comes from another part of the program"
    )]
    pub fn finish<F: Flash>(
        &mut self,
        storage: &mut Storage,
        flash: &mut F,
        connection: u32,
        proof: &[u8],
        bond: &[u8; 47],
        keys: &mut Option<ConnectionKeys>,
        now_ms: u64,
    ) -> Result<Paired, Refusal> {
        *keys = None;
        self.end_if_late(now_ms);
        let running = self.running.take_if(|r| r.connection == connection);
        let known = running.ok_or(Refusal::NotProved)?.known;
        let confirm = code::after(CODE_CONFIRM, proof);
        // Only these leave the part whose stack is cleared, and `place` before there is a key. An error or a `None` from
        // there has unused bytes, and with them a word of a key came out.
        let mut place = Err(Refusal::NotProved);
        let mut id = PhoneId([0; 16]);
        let is_stored = apart(|| {
            let is_stored = self.verifier.confirm(confirm, |shared| {
                place = place_for(storage, flash, known, None, Some(bond));
                let Ok((number, role, _)) = place else {
                    return false;
                };
                let (new_id, key, new_keys) = code::keys(shared);
                id = new_id;
                let bond = *bond;
                let phone = Phone {
                    role,
                    id,
                    key,
                    bond,
                };
                let is_stored = phone.store(storage, flash, number).is_ok();
                if is_stored {
                    *keys = Some(new_keys);
                }
                is_stored
            });
            is_stored.unwrap_or(false)
        });
        let (_, role, replaced) = place?;
        if !is_stored {
            return Err(Refusal::Failed);
        }
        self.open_until = 0;
        self.blocked_until = 0;
        // The phone is paired, also if this fails. Then only the next wait comes sooner.
        let _ = set_count(storage, flash, 0);
        Ok(Paired { id, role, replaced })
    }

    /// A connection has ended. If its proof was not finished, its secrets are cleared, the try stays counted, and
    /// the next phone may start.
    pub fn gone(&mut self, connection: u32) {
        if self
            .running
            .as_ref()
            .is_some_and(|r| r.connection == connection)
        {
            self.end();
        }
    }

    /// Ends a proof whose 10 seconds are over, and clears its secrets. Returns after how many milliseconds the program
    /// has to call this again, or `None` if no proof runs. Then ask again after the next [`Pairing::start`].
    ///
    /// All other calls that change a proof look at the time too. This one is for a phone that falls silent and stays
    /// connected.
    pub fn tick(&mut self, now_ms: u64) -> Option<u32> {
        self.end_if_late(now_ms);
        let running = self.running.as_ref()?;
        Some((running.until - now_ms) as u32)
    }

    fn end_if_late(&mut self, now_ms: u64) {
        if self.running.as_ref().is_some_and(|r| now_ms >= r.until) {
            self.end();
        }
    }

    /// Whatever ran is over, and its secrets are cleared.
    fn end(&mut self) {
        self.running = None;
        self.verifier.wipe();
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
        // It reads the keys of all phones.
        apart(|| {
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
        })
    }

    /// The factory reset. End all connections first, call this only when somebody at the device
    /// asks for it, and restart afterwards. `clear` removes the settings of the product with
    /// `clear_owner`, and not with `clear`, which would also remove the count of tries. It may run
    /// again after a power cut.
    ///
    /// Its first write says that a reset runs. From then on, [`Pairing::open`] finishes it after a
    /// power cut. The count of tries stays, and a wait goes on. If the settings cannot be written, it still
    /// erases the phones, and then returns the error.
    ///
    /// **After settings that were lost through damage, nobody can pair, also not after this.** It returns `Ok` then, and
    /// the phones are gone, but [`Pairing::check`] says [`Refusal::Failed`], because the count of tries is not known.
    /// What helps then is not decided.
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
        self.end();
    }
}

/// Where a phone with the label code would be stored, the role that it would get, and the phone that is there now. With
/// `taken` or `bond`, also whether its address is free. It is never the place of an owner, whatever Bluetooth keys the
/// phone has.
fn place_for<F: Flash>(
    storage: &Storage,
    flash: &mut F,
    known: Option<PhoneId>,
    taken_place: Option<usize>,
    bond: Option<&[u8; 47]>,
) -> Result<(usize, Role, Option<PhoneId>), Refusal> {
    let places = places(storage, flash).map_err(|_| Refusal::Failed)?;
    let taken = || {
        places
            .iter()
            .enumerate()
            .filter_map(|(n, p)| Some((n, p.phone()?)))
    };
    let is_known = |phone: &Phone| Some(phone.id) == known;
    let has_address = |n: usize, phone: &Phone| {
        taken_place == Some(n) || bond.is_some_and(|bond| phone.has_address(bond))
    };
    let mut owner = taken().filter(|(_, phone)| phone.role == Role::Owner);
    if owner.any(|(n, phone)| is_known(phone) || has_address(n, phone)) {
        return Err(Refusal::OwnersPlace);
    }
    if taken().any(|(n, phone)| !is_known(phone) && has_address(n, phone)) {
        return Err(Refusal::NotAllowed);
    }
    if let Some((n, _)) = taken().find(|(_, phone)| is_known(phone)) {
        return Ok((n, Role::User, known));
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
    Ok((free.ok_or(Refusal::NotAllowed)?, role, None))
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
