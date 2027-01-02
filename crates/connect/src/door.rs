//! Who may come in. This is the part that takes long: it calculates, and it writes to flash.

use auris_bluetooth_device::Key;
use auris_boot::Flash;
use auris_pairing::{
    Answer, CODE_BEGIN, CODE_CONFIRM, CODE_SHARE, Candidate, CodeRecord, ConnectionKeys, DeviceId,
    FIRST, Known, KnownPhones, KnownProof, NAME_MAX, OPEN_MS, PHONES, Pairing, PhoneId, Refusal,
    SECOND,
};
use auris_protocol::{
    Verified,
    auris::{Reason, Role},
    limits,
};
use auris_storage::{Error, Storage};
use embassy_futures::select::select;
use embassy_time::{Duration, Instant, Timer};
use zeroize::Zeroize;

use crate::desk::{Ask, Bytes, Desk, Reply, Said, What};

/// How long the pause after a piece of the calculation is, so that less urgent threads get a turn too.
const PAUSE: Duration = Duration::from_millis(1);
/// A connection that has to end does so at once, unless its program does not call the session. Nothing waits longer for it,
/// so after this time the answer leaves although the old phone may still be connected.
const ENDING: Duration = Duration::from_secs(2);

/// What the door has just done. A program needs it only for a light, a screen or a log. It holds nothing secret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    /// A new phone has proved the label code, and is stored with this role.
    Paired(Role),
    /// A known phone has shown its key, and has this role.
    CameBack(Role),
    /// The same, but its new Bluetooth keys could not be stored. So the phone has to pair in Bluetooth again next
    /// time. **The app cannot see that yet.** [`Refusal::NotAllowed`] means that its address belongs to another phone.
    CameBackWithoutKeys(Role, Refusal),
    /// A phone was refused.
    Refused(Refusal),
    /// The owner has changed the name: [`Desk::name`].
    Renamed,
    /// The owner has removed all other phones.
    ForgotOthers,
}

/// What the door knows of one connection.
#[derive(Default)]
struct Place {
    connection: u32,
    /// There is one for each connection. It holds keys only within [`Door::step`].
    proof: Option<KnownProof>,
    /// The phone whose place it wants. If storing fails, that one may be gone.
    wants: Option<PhoneId>,
    /// Who it is, once it has proved that.
    phone: Option<PhoneId>,
}

/// An answer that leaves when the connections of the phones that are gone have ended.
struct Held {
    seat: usize,
    connection: u32,
    reply: Reply,
    until: Instant,
}

/// Checks who a phone is, stores the phones, and does what only the owner may ask for. It has the label code and the
/// rules of `auris-pairing`. **No outside expert has reviewed any of this.**
///
/// Run it in a thread of its own that is less urgent than that of Bluetooth. That thread also has the storage. Each
/// [`step`](Self::step) does one piece of work and can take a tenth of a second on the ESP32. Meanwhile, Bluetooth and
/// the other phones go on.
///
/// ```ignore
/// loop {
///     door.wait().await;
///     door.step(&mut storage, &mut flash, random::fill);
/// }
/// ```
///
/// **Leave it in its place** after the first step. It holds keys for a short time, and a move would leave a copy.
pub struct Door<'a> {
    desk: &'a Desk,
    record: CodeRecord<'a>,
    pairing: Pairing,
    known: KnownPhones,
    places: [Place; limits::PHONES],
    /// The seat whose share is being answered.
    calculates: Option<usize>,
    /// The seat of the last question. The other one is next.
    asked_last: usize,
    /// The last step answered a question, so now the calculation has its turn.
    calculation_is_next: bool,
    held: Option<Held>,
    /// The Bluetooth keys of the connection that asks.
    bond: [u8; Key::SIZE],
    keys: Option<ConnectionKeys>,
    verified: Verified,
    opened_at: Instant,
    /// When there is something to do, if no phone asks before.
    next: Option<Instant>,
}

impl<'a> Door<'a> {
    /// Call it once at the start, before anything else uses the pairing keys. If the power went during a factory reset,
    /// this finishes it. `clear` is that of [`Door::reset`].
    ///
    /// `device` is the ID of this device, and `record` checks its label code. Both come from the factory data. **Give the same
    /// ID in the answer to `GetDevice`.** The app compares the two.
    pub fn open<F: Flash>(
        desk: &'a Desk,
        storage: &mut Storage,
        flash: &mut F,
        device: DeviceId,
        record: CodeRecord<'a>,
        clear: impl FnOnce(&mut Storage, &mut F) -> Result<(), Error<F::Error>>,
    ) -> Result<Self, Error<F::Error>> {
        let now = Instant::now();
        let pairing = Pairing::open(storage, flash, device, now.as_millis(), clear)?;
        let known = pairing.known_phones();
        let door = Self {
            desk,
            record,
            pairing,
            known,
            places: Default::default(),
            calculates: None,
            asked_last: limits::PHONES - 1,
            calculation_is_next: false,
            held: None,
            bond: [0; Key::SIZE],
            keys: None,
            verified: Verified::nobody(),
            opened_at: now,
            next: None,
        };
        door.publish(storage, flash)?;
        let name = &mut [0; NAME_MAX];
        let name = auris_pairing::name(storage, flash, name).unwrap_or_default();
        desk.set_name(name.unwrap_or_default());
        Ok(door)
    }

    /// Somebody pressed the button. New phones may pair for 60 seconds.
    pub fn button(&mut self) {
        self.opened_at = Instant::now();
        self.pairing.button(self.opened_at.as_millis());
        self.tell_open();
    }

    /// Whether new phones may pair now, for a light.
    pub fn is_open(&self) -> bool {
        self.pairing.is_open(Instant::now().as_millis())
    }

    /// Waits until [`step`](Self::step) has something to do. It can be given up, for example with `select`.
    pub async fn wait(&mut self) {
        let asks = self.desk.door.wait();
        match self.next {
            Some(at) => {
                select(asks, Timer::at(at)).await;
            }
            None => asks.await,
        }
        // If the next call is given up, this has not been done yet.
        self.next = Some(Instant::MIN);
    }

    /// Does one piece of work. `fill` fills all bytes with random numbers that nobody can guess, and says whether that
    /// worked: `random::fill` of `auris`, while the radio is on.
    pub fn step<F: Flash>(
        &mut self,
        storage: &mut Storage,
        flash: &mut F,
        fill: impl FnMut(&mut [u8]) -> bool,
    ) -> Option<News> {
        self.follow();
        let mut next = self.pairing.tick(now_ms()).map(after);
        let mut sooner = |at: Instant| next = Some(next.map_or(at, |next| next.min(at)));
        let mut news = None;
        if let Some(held) = self.held.take() {
            if self.desk.is_ending() && Instant::now() < held.until {
                sooner(held.until);
                self.held = Some(held);
                self.next = next;
                return None;
            }
            self.answer(held.seat, held.connection, held.reply);
        } else if let Some((seat, connection, ask)) = self.next_question() {
            // It may have sat down since.
            self.follow();
            let done = self.decide(storage, flash, fill, seat, connection, ask);
            self.bond.zeroize();
            news = self.say(seat, connection, done);
            self.asked_last = seat;
            self.calculation_is_next = true;
        } else if let Some(seat) = self.calculates {
            self.calculation_is_next = false;
            let connection = self.places[seat].connection;
            match self.pairing.answer(connection, now_ms()) {
                Ok(Answer::Again) => sooner(Instant::now() + PAUSE),
                Ok(Answer::Wait { ms }) => sooner(after(ms)),
                Ok(Answer::Send(proof)) => {
                    self.calculates = None;
                    self.answer(seat, connection, go_on(&proof));
                }
                Err(refusal) => {
                    self.calculates = None;
                    news = self.say(seat, connection, Err(refusal));
                }
            }
            // The first piece is done, and the next one waits for its time.
            if self.calculates.is_some() {
                self.finish_step(next);
                return news;
            }
        }
        if let Some(held) = &self.held {
            sooner(held.until);
        }
        if self.calculates.is_some() {
            sooner(Instant::now());
        }
        self.finish_step(next);
        news
    }

    /// One question, and then one piece of the calculation, if there are both. Otherwise a phone that asks again and again
    /// could stop the pairing of another one, and that would not even cost it a try.
    fn next_question(&mut self) -> Option<(usize, u32, Ask)> {
        if self.calculation_is_next && self.calculates.is_some() {
            return None;
        }
        self.desk.question(self.asked_last, &mut self.bond)
    }

    fn finish_step(&mut self, next: Option<Instant>) {
        self.tell_open();
        let has_question = self.held.is_none() && self.desk.has_question();
        self.next = if has_question {
            Some(Instant::MIN)
        } else {
            next
        };
    }

    /// The factory reset: removes all phones and the name, and lets the first phone become the owner again. Call it only
    /// when somebody at the device asks for it, **and restart afterwards**. `clear` removes the settings of the product.
    /// It may run again after a power cut. [`Pairing::reset`] says more.
    ///
    /// It ends all connections first, and waits up to 2 seconds for that.
    pub async fn reset<F: Flash>(
        &mut self,
        storage: &mut Storage,
        flash: &mut F,
        clear: impl FnOnce(&mut Storage, &mut F) -> Result<(), Error<F::Error>>,
    ) -> Result<(), Error<F::Error>> {
        self.held = None;
        self.verified.clear();
        self.calculates = None;
        self.follow();
        for (seat, place) in self.places.iter().enumerate() {
            self.desk.end(seat, place.connection);
        }
        let until = Instant::now() + ENDING;
        while self.desk.is_ending() && Instant::now() < until {
            select(self.desk.door.wait(), Timer::at(until)).await;
        }
        self.follow();
        let done = self.pairing.reset(storage, flash, clear);
        self.desk.set_name("");
        self.tell_open();
        self.publish(storage, flash)?;
        self.next = Some(Instant::MIN);
        done
    }

    /// Clears what belongs to connections that have ended.
    fn follow(&mut self) {
        for (seat, place) in self.places.iter_mut().enumerate() {
            let connection = self.desk.seat(seat, |seat| seat.connection);
            if place.connection == connection {
                continue;
            }
            self.pairing.gone(place.connection);
            if self.calculates == Some(seat) {
                self.calculates = None;
            }
            *place = Place {
                connection,
                ..Place::default()
            };
        }
    }

    /// Everything that a phone can ask for. No secret is in what this gives. After [`Said::Proved`], the keys are in
    /// `self.verified`.
    ///
    /// **The order of the messages of both proofs is in [`Door::prove`] alone.**
    fn decide<F: Flash>(
        &mut self,
        storage: &mut Storage,
        flash: &mut F,
        fill: impl FnMut(&mut [u8]) -> bool,
        seat: usize,
        connection: u32,
        ask: Ask,
    ) -> Result<(Option<Reply>, Option<News>), Refusal> {
        if self.places[seat].connection != connection {
            // It has gone, and nobody hears the answer.
            return Ok((None, None));
        }
        match ask.what {
            What::Prove => self.prove(storage, flash, fill, seat, &ask),
            What::SetName => {
                let name = core::str::from_utf8(&ask.bytes).unwrap_or_default();
                auris_pairing::set_name(storage, flash, name)?;
                self.desk.set_name(name);
                Ok((Some(Said::Done.into()), Some(News::Renamed)))
            }
            What::ForgetOthers => {
                let owner = self.places[seat].phone.ok_or(Refusal::NotAllowed)?;
                let done = self.pairing.forget_others(storage, flash, &owner);
                if done == Err(Refusal::NotAllowed) {
                    return Err(Refusal::NotAllowed);
                }
                // After an error, some of them may be gone.
                self.end_phones(|phone| *phone != owner);
                let published = self.publish(storage, flash);
                done.and(published.map_err(|_| Refusal::Failed))?;
                Ok((Some(Said::Done.into()), Some(News::ForgotOthers)))
            }
        }
    }

    /// One part of a proof. This is the one place that knows the order of the messages:
    ///
    /// | The app sends in `Prove` | The device answers |
    /// |---|---|
    /// | [`CODE_BEGIN`] | cost and salt, or why it may not try |
    /// | [`CODE_SHARE`] and its share | its own share and proof, and its ID, later: [`Door::step`] calculates them |
    /// | [`CODE_CONFIRM`] and its proof | `Proved`, the first sealed message |
    /// | [`FIRST`], its ID and a random number | a random number and its proof |
    /// | [`SECOND`] and its proof | `Proved`, the first sealed message |
    ///
    /// The app of a new phone stores the ID and its key before it sends [`CODE_CONFIRM`]. So it can come back if it
    /// never hears `Proved`.
    fn prove<F: Flash>(
        &mut self,
        storage: &mut Storage,
        flash: &mut F,
        fill: impl FnMut(&mut [u8]) -> bool,
        seat: usize,
        ask: &Ask,
    ) -> Result<(Option<Reply>, Option<News>), Refusal> {
        let now_ms = now_ms();
        let place = &mut self.places[seat];
        let proof = &ask.bytes[..];
        let taken = ask.taken.map(usize::from);
        match proof {
            [CODE_BEGIN] | [CODE_SHARE, ..] => {
                let known = match taken {
                    None if ask.has_bond => phone_with(storage, flash, &self.bond)?,
                    _ => None,
                };
                self.pairing.check(storage, flash, known, taken, now_ms)?;
                if !ask.has_bond {
                    // It could not come back.
                    return Err(Refusal::NotAllowed);
                }
                if proof.len() == 1 && proof[0] == CODE_BEGIN {
                    return Ok((Some(go_on(&self.record.first_answer())), None));
                }
                let candidate = Candidate {
                    connection: place.connection,
                    known,
                    taken,
                    hello: &ask.hello,
                    welcome: &ask.welcome,
                    proof,
                };
                self.pairing
                    .start(storage, flash, &self.record, &candidate, fill, now_ms)?;
                place.wants = known;
                // The time of another one is over, and it has not heard that yet. Its session waits for an answer.
                if let Some(late) = self.calculates.replace(seat).filter(|&late| late != seat) {
                    let connection = self.places[late].connection;
                    self.answer(late, connection, refused(Refusal::NotProved));
                }
                Ok((None, None))
            }
            [CODE_CONFIRM, ..] => {
                if !ask.has_bond {
                    self.pairing.gone(place.connection);
                    return Err(Refusal::NotAllowed);
                }
                let paired = self.pairing.finish(
                    storage,
                    flash,
                    place.connection,
                    proof,
                    &self.bond,
                    &mut self.keys,
                    now_ms,
                );
                let wanted = place.wants.take();
                let paired = match paired {
                    Ok(paired) => paired,
                    Err(refusal) => {
                        // The new phone may be in flash in its place, without a role in this connection.
                        if refusal == Refusal::Failed {
                            self.end_phones(|phone| Some(*phone) == wanted);
                            let _ = self.publish(storage, flash);
                        }
                        return Err(refusal);
                    }
                };
                self.verified.by_code(&paired, &mut self.keys);
                place.phone = Some(paired.id());
                let replaced = paired.replaced();
                self.end_phones(|phone| Some(*phone) == replaced && *phone != paired.id());
                // Without this, the phone has to pair in Bluetooth once more. It is paired all the same.
                let _ = self.publish(storage, flash);
                Ok((
                    Some(Said::Proved.into()),
                    Some(News::Paired(role(paired.role()))),
                ))
            }
            [FIRST, ..] => {
                if place.proof.is_some() {
                    return Err(Refusal::NotProved);
                }
                let proof_of = place
                    .proof
                    .insert(KnownProof::new(&ask.hello, &ask.welcome));
                let answer = proof_of.begin(&mut self.known, storage, flash, proof, fill, now_ms);
                Ok((Some(go_on(&answer?)), None))
            }
            [SECOND, ..] => {
                let proof_of = place.proof.as_mut().ok_or(Refusal::NotProved)?;
                let proved = proof_of.finish(storage, flash, proof, now_ms)?;
                let (id, role) = (proved.id(), role(proved.role()));
                // It changes nothing if the connection uses the stored keys.
                let stored = match ask.has_bond {
                    true => proved.replace_bond(storage, flash, taken, &self.bond),
                    false => Ok(()),
                };
                self.verified.by_key(proof_of);
                place.phone = Some(id);
                let _ = self.publish(storage, flash);
                let news = match stored {
                    Ok(()) => News::CameBack(role),
                    Err(refusal) => News::CameBackWithoutKeys(role, refusal),
                };
                Ok((Some(Said::Proved.into()), Some(news)))
            }
            _ => Err(Refusal::NotProved),
        }
    }

    /// Answers a question, or lets the answer wait until the connections have ended that have to.
    fn say(
        &mut self,
        seat: usize,
        connection: u32,
        done: Result<(Option<Reply>, Option<News>), Refusal>,
    ) -> Option<News> {
        let (reply, news) = match done {
            Ok(done) => done,
            Err(refusal) => (Some(refused(refusal)), Some(News::Refused(refusal))),
        };
        if let Some(reply) = reply {
            if self.desk.is_ending() {
                self.held = Some(Held {
                    seat,
                    connection,
                    reply,
                    until: Instant::now() + ENDING,
                });
            } else {
                self.answer(seat, connection, reply);
            }
        }
        news
    }

    fn answer(&mut self, seat: usize, connection: u32, reply: Reply) {
        self.desk
            .answer(seat, connection, reply, &mut self.verified);
    }

    /// The one place that ends the connections of phones that the device does not know any more.
    fn end_phones(&mut self, is_gone: impl Fn(&PhoneId) -> bool) {
        for (seat, place) in self.places.iter_mut().enumerate() {
            if place.phone.as_ref().is_some_and(&is_gone) {
                place.phone = None;
                self.desk.end(seat, place.connection);
            }
        }
    }

    /// Tells Bluetooth which phones are stored now.
    fn publish<F: Flash>(&self, storage: &Storage, flash: &mut F) -> Result<(), Error<F::Error>> {
        let mut known = NOBODY;
        auris_pairing::read_known(storage, flash, &mut known)?;
        let keys = known
            .each_ref()
            .map(|phone| phone.as_ref().map(|phone| &phone.bond));
        let roles = known
            .each_ref()
            .map(|phone| phone.as_ref().map_or(Role::None, |phone| role(phone.role)));
        self.desk.publish(keys, roles);
        Ok(())
    }

    fn tell_open(&self) {
        let until = self.opened_at + Duration::from_millis(OPEN_MS);
        self.desk.open_until(self.is_open().then_some(until));
    }
}

const NOBODY: [Option<Known>; PHONES] = [const { None }; PHONES];

/// The phone whose stored Bluetooth keys these are.
fn phone_with<F: Flash>(
    storage: &Storage,
    flash: &mut F,
    bond: &[u8; Key::SIZE],
) -> Result<Option<PhoneId>, Refusal> {
    let mut known = NOBODY;
    auris_pairing::read_known(storage, flash, &mut known).map_err(|_| Refusal::Failed)?;
    let Some(key) = Key::from_bytes(bond) else {
        return Ok(None);
    };
    let is_it = |phone: &&Known| {
        Key::from_bytes(&phone.bond).is_some_and(|stored| stored.is_same_phone(&key))
    };
    Ok(known.iter().flatten().find(is_it).map(|phone| phone.id))
}

fn now_ms() -> u64 {
    Instant::now().as_millis()
}

fn after(ms: u32) -> Instant {
    Instant::now() + Duration::from_millis(ms.into())
}

fn go_on(proof: &[u8]) -> Reply {
    Reply {
        proof: Bytes::new(proof).expect("the longest one has room"),
        ..Said::Continue.into()
    }
}

fn role(role: auris_pairing::Role) -> Role {
    match role {
        auris_pairing::Role::User => Role::User,
        auris_pairing::Role::Owner => Role::Owner,
    }
}

/// The reasons that a phone hears.
fn refused(refusal: Refusal) -> Reply {
    let (reason, wait_ms) = match refusal {
        Refusal::Closed => (Reason::Closed, 0),
        Refusal::Blocked { wait_ms } => (Reason::Blocked, wait_ms),
        Refusal::Busy { wait_ms } => (Reason::Busy, wait_ms),
        Refusal::NotAllowed => (Reason::NotAllowed, 0),
        Refusal::OwnersPlace => (Reason::OwnersPlace, 0),
        Refusal::NotProved => (Reason::NotProved, 0),
        Refusal::Failed => (Reason::Failed, 0),
    };
    Reply {
        wait_ms,
        ..Said::Refused(reason).into()
    }
}
