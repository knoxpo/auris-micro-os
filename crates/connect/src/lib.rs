//! Carries the messages of `auris-protocol` over Bluetooth. Programs use it as `auris::connect`.
//!
//! - [`Connect`] is the Bluetooth service, for a device with `#[bluetooth::device]`.
//! - A [`Session`] is one connected phone. It joins and cuts frames, answers what needs no program, seals and opens
//!   messages, sends in the right order, and disconnects a phone that takes too long.
//! - The [`Door`] checks who the phones are, and stores them. It runs in a less urgent thread, because that takes long.
//! - The [`Desk`] is where the two meet.
//! - [`Shared`] has the state and the leases, for a product with these. It wakes and answers all phones.
//!
//! A phone that has proved nothing gets only Welcome, the parts of its proof and refusals. After at most 95 seconds, the
//! device ends its connection. If the door works on a question of this phone just then, it ends with the answer. If the
//! phone does not confirm the end, it keeps its place for up to 32 seconds more. After the proof of the label code, or of
//! the key from it, the phone has its role, and every message is sealed both ways.
//!
//! **No outside expert has reviewed the proofs, the sealing or how they are joined here.** Do not rely on them before
//! somebody has.
//!
//! This package is apart from `auris-protocol` because it needs Bluetooth and a clock, and that one needs
//! neither.
#![cfg_attr(not(test), no_std)]
#![cfg_attr(not(test), forbid(unsafe_code))]

mod desk;
mod door;
mod sending;
mod shared;

use core::{cell::Cell, convert::Infallible, future::pending, mem, num::NonZeroU32, pin::pin};

use auris_bluetooth_device::Reason as Left;
use auris_bluetooth_device::{AsGatt, Builder, Event, NoKey, Phone, Service, Uuid, Value, Write};
pub use auris_pairing::{CODE_RECORD, CodeRecord, DeviceId, Refusal, read_factory_data};
pub use auris_protocol as protocol;
use auris_protocol::{
    Answer, Characteristic, Connection, Header, Joiner, MAX_FRAME, Message, Received, Requests,
    SEAL_END, SEAL_START, Ticket, Verified,
    auris::{Done, ForgetOthers, Reason, Request, Role, SetName, Welcome},
    limits,
};
use embassy_futures::select::{Either, Either3, select, select3};
use embassy_time::{Duration, Instant, Timer};

pub use desk::Desk;
use desk::{Ask, Bytes, Said, What};
pub use door::{Door, News};
use sending::{Failed, Line, Sending};
pub use shared::Shared;

type Frame = heapless::Vec<u8, MAX_FRAME>;

/// The Bluetooth service of Auris Connect. Put it first in the struct of the device, because the device
/// advertises its first service. A phone can use it only over an encrypted connection.
pub struct Connect {
    request: Value<Frame>,
    reply: Value<Frame>,
    telemetry: Value<Frame>,
    /// No two connections since the start have the same number.
    connections: Cell<u32>,
}

/// These never change. Only the slot differs.
const fn uuid(slot: u8) -> Uuid {
    let first = 0x69f30000_29fd_4372_ad4f_3aba0053171f_u128;
    Uuid::new_long((first + ((slot as u128) << 96)).to_le_bytes())
}

// Written by hand, because the decorator for a service names the `auris` package, which needs this one.
impl Service for Connect {
    const UUID: Uuid = uuid(1);
    /// One for the service, two for each value, and one for each that a phone can subscribe to.
    const ENTRIES: usize = 1 + 2 + 3 + 3;
    const BYTES: usize = 3 * Frame::MAX_SIZE;
    const NOTIFY: usize = 2;

    fn build<const N: usize>(mut to: Builder<'_, '_, N>) -> Self {
        // The bits that Bluetooth has for them.
        const WRITE: u8 = 0x08;
        const NOTIFY: u8 = 0x10;
        Self {
            request: to.value(uuid(2), WRITE, true, Frame::new()),
            reply: to.value(uuid(3), NOTIFY, true, Frame::new()),
            telemetry: to.value(uuid(4), NOTIFY, true, Frame::new()),
            connections: Cell::new(0),
        }
    }

    fn check(&self, handle: u16, bytes: &[u8]) -> Option<bool> {
        self.request.check(handle, bytes)
    }
}

impl Connect {
    /// Talks with a phone that has just connected. `schema` is the `VERSION` of the product's messages.
    pub fn session<'c, 'p>(
        &'c self,
        phone: Phone<'p>,
        schema: [u8; 2],
        desk: &'c Desk,
    ) -> Session<'c, 'p> {
        // 0 stands for nobody.
        let next = |n: u32| n.checked_add(1).unwrap_or(1);
        self.connections.update(next);
        Session {
            service: self,
            desk,
            seat: desk.sit(self.connections.get()),
            asked: None,
            phone: Some(phone),
            // It may turn out to be a known one, when it encrypts the connection.
            connection: Connection::new(self.connections.get(), schema, Role::None),
            joiner: Joiner::new(),
            message_waits: false,
            event: None,
            sending: Sending::new(),
            tell_when_sent: false,
            event_was_last: false,
            event_is_next: false,
            progress: Progress {
                stage: Stage::Encryption,
                since: Instant::now(),
            },
            ended: Ended::Stuck,
        }
    }
}

/// How far a phone without a proof has come. Each stage has a time limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// It has not encrypted the connection yet.
    Encryption,
    /// It has not said Hello yet.
    Hello,
    /// It has not proved the label code, or the key that it got from it.
    Proof,
}

impl Stage {
    const fn limit(self) -> Duration {
        let ms = match self {
            Self::Encryption => limits::ENCRYPTION_MS,
            Self::Hello => limits::HELLO_MS,
            Self::Proof => limits::PROOF_MS,
        };
        Duration::from_millis(ms as u64)
    }
}

/// The stage of a phone, and since when.
struct Progress {
    stage: Stage,
    since: Instant,
}

impl Progress {
    /// Only the first time counts, so a phone cannot get more time.
    fn reached(&mut self, stage: Stage) {
        if stage > self.stage {
            self.stage = stage;
            self.since = Instant::now();
        }
    }
}

/// Why there is no connection any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// The phone has gone, or is out of reach.
    Disconnected(Left),
    /// The phone took too long in this stage, so the device has disconnected it.
    TooSlow(Stage),
    /// The phone took nothing for 4 seconds, or asked more and more without waiting for the answers. So the
    /// device has disconnected it. This also comes if a frame could not be sent for 5 seconds, for example because
    /// the device has no memory for packets.
    ///
    /// It can also be a good phone: one that meets the device only every 2 seconds has no reserve in the 4 seconds, and
    /// goes if one packet is lost on the air.
    Stuck,
    /// After the proof, something came that the phone has not sealed as the next message. Or it stopped to listen to
    /// the replies, and something was on its way to it. Somebody between the two may have changed something, or one side
    /// has a mistake.
    Broken,
    /// The device does not know this phone any more: the owner has removed it, another phone has taken its place with the
    /// label code, or there was a factory reset.
    Removed,
}

/// What has happened in a [`Session`].
pub enum Next<'p> {
    /// A whole message has come. Call [`Session::receive`], which answers most of them by itself.
    Message,
    /// There is room for more: what the program gave to the session is with the Bluetooth host. This also comes
    /// if there was no room the last time.
    Sent,
    /// The phone writes a value of another service of this device.
    Write(Write<'p>),
    /// The connection has ended. Nothing is left of it, and nothing comes after this.
    Ended(Ended),
}

/// A request that a phone may make. It waits for one reply.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "the phone waits for a reply"]
pub enum Asked<'a, C> {
    Auris(Ticket, Request<'a>),
    /// A command of the product.
    Product(Ticket, C),
}

/// One connected phone. Dropping it ends the connection.
///
/// **Leave it in its place after the first [`next`](Self::next).** It holds the keys of the connection, and a move would
/// leave a copy of them in memory.
///
/// The program calls [`next`](Self::next) again and again. Everything is sent in there, and there the time
/// limits are measured.
///
/// If the program always has something to send, that and what the phone writes take turns.
///
/// A phone that takes no packets has to go after 4 seconds. It does not keep the others waiting, if the controller has
/// at least 3 places for each phone.
pub struct Session<'c, 'p> {
    service: &'c Connect,
    desk: &'c Desk,
    /// `None` if more phones are connected than the desk has places. Such a phone can prove nothing.
    seat: Option<usize>,
    /// The request that waits for the door.
    asked: Option<Ticket>,
    /// `None` after the end.
    phone: Option<Phone<'p>>,
    connection: Connection,
    joiner: Joiner<{ limits::MESSAGE }>,
    /// The joiner has a whole message that the program has not looked at.
    message_waits: bool,
    /// It came while something was still being sent.
    event: Option<Event<'p>>,
    sending: Sending,
    /// The program has sent something, or there was no room for it.
    tell_when_sent: bool,
    /// Since the last [`Next::Sent`], the phone had its turn.
    event_was_last: bool,
    /// An event waits until everything is sent, so the program may not add more.
    event_is_next: bool,
    progress: Progress,
    /// Only counts without a phone.
    ended: Ended,
}

impl<'p> Session<'_, 'p> {
    /// Waits until something happens. It can be given up while it waits, for example with `select`, and
    /// then the next call goes on. Nothing gets lost.
    pub async fn next(&mut self) -> Next<'p> {
        loop {
            // First, because the phone may be in now.
            self.hear_the_door();
            // Also for a phone that never stops writing.
            if self.deadline().is_some_and(|end| Instant::now() >= end) {
                self.end(Ended::TooSlow(self.progress.stage));
            }
            if self.connection.has_ended() {
                self.end(Ended::Broken);
            }
            if self.phone.is_none() {
                return Next::Ended(self.ended);
            }
            if self.message_waits {
                return Next::Message;
            }
            // While something is being sent, there is no room for the answer to a new message.
            let sent = self.sending.is_empty();
            // One turn for the program, and one for the phone. Otherwise one of them could keep the other
            // waiting for ever.
            let turn = self.event.is_none() || self.event_was_last;
            if sent && turn && mem::take(&mut self.tell_when_sent) {
                self.event_was_last = false;
                self.event_is_next = false;
                return Next::Sent;
            }
            if sent || matches!(self.event, Some(Event::Disconnected(_))) {
                self.event_was_last = self.event.is_some();
                self.event_is_next = false;
                match self.event.take() {
                    Some(Event::Disconnected(Left::STUCK)) => self.end(Ended::Stuck),
                    Some(Event::Disconnected(reason)) => self.end(Ended::Disconnected(reason)),
                    Some(Event::Paired) => self.progress.reached(Stage::Hello),
                    // Only what Welcome tells the app. It allows nothing.
                    Some(Event::Known(place)) => self.connection.remember(self.desk.role(place)),
                    Some(Event::Write(write)) => {
                        if let Some(write) = self.take(write).await {
                            return Next::Write(write);
                        }
                    }
                    Some(_) => {}
                    None => self.wait_for_event().await,
                }
            } else {
                self.event_is_next = self.event.is_some();
                self.wait_for_event().await;
            }
        }
    }

    /// Looks at the message that has come. `None` if there is nothing to do for the program: the answer is
    /// on its way, or the door works on it. That is so for both proofs, and for `SetName` and `ForgetOthers` of the owner.
    ///
    /// `holds` gives the number of the lease of a scope, if this phone holds it. A product without leases
    /// passes `|_| None`. For one with leases or state, use [`Shared::receive`], which does all that.
    pub fn receive<'s, C: Requests<'s>>(
        &'s mut self,
        holds: impl FnOnce(u8) -> Option<NonZeroU32>,
    ) -> Option<Asked<'s, C>> {
        self.receive_and(holds, |_, ticket, request| Err((ticket, request)))
    }

    /// `own` answers a request to Auris that needs more than this session. It gives back what is for the program.
    fn receive_and<'s, C: Requests<'s>>(
        &'s mut self,
        holds: impl FnOnce(u8) -> Option<NonZeroU32>,
        own: impl FnOnce(
            &mut Connection,
            Ticket,
            Request<'s>,
        ) -> Result<Option<Answer>, (Ticket, Request<'s>)>,
    ) -> Option<Asked<'s, C>> {
        if !mem::take(&mut self.message_waits) {
            return None;
        }
        // The device may have forgotten this phone since the last `next`.
        if self.seat.is_some_and(|seat| self.desk.must_end(seat)) {
            return None;
        }
        let message = self.joiner.message()?;
        let message = match self.connection.is_sealed() {
            true => &message[SEAL_START..message.len() - SEAL_END],
            false => message,
        };
        let (ticket, what, bytes) = match self.connection.receive(message, holds) {
            Received::Prove(ticket, proof) => {
                // A longer one is no part of a proof. Nothing is, if it is empty.
                (ticket, What::Prove, Bytes::new(proof))
            }
            Received::Auris(ticket, Request::SetName(SetName { name })) => {
                (ticket, What::SetName, Bytes::new(name.as_bytes()))
            }
            Received::Auris(ticket, Request::ForgetOthers(ForgetOthers)) => {
                (ticket, What::ForgetOthers, None)
            }
            Received::Auris(ticket, request) => {
                return match own(&mut self.connection, ticket, request) {
                    Ok(answer) => {
                        if let Some(answer) = answer {
                            say(&mut self.connection, &mut self.sending, &answer);
                        }
                        None
                    }
                    Err((ticket, request)) => Some(Asked::Auris(ticket, request)),
                };
            }
            Received::Product(ticket, command) => return Some(Asked::Product(ticket, command)),
            Received::Answer(answer) => {
                let header = Header::split(&answer).map(|(h, _)| (h.group, h.kind));
                say(&mut self.connection, &mut self.sending, &answer);
                if header == Some((Welcome::GROUP, Welcome::KIND)) {
                    self.progress.reached(Stage::Proof);
                }
                return None;
            }
        };
        let phone = self.phone.as_ref()?;
        let start = self
            .connection
            .start()
            .and_then(|(hello, welcome)| Some((Bytes::new(hello)?, Bytes::new(welcome)?)));
        let (Some(seat), None, Some((hello, welcome))) = (self.seat, &self.asked, start) else {
            let refusal = self
                .connection
                .refuse(ticket, Reason::Busy, limits::BUSY_MS);
            if let Some(refusal) = refusal {
                say(&mut self.connection, &mut self.sending, &refusal);
            }
            return None;
        };
        let (bond, taken) = match phone.key() {
            Ok(key) => (Some(key), None),
            Err(NoKey::Taken { place, key }) => (key, u8::try_from(place).ok()),
            Err(_) => (None, None),
        };
        let ask = Ask {
            what,
            bytes: bytes.unwrap_or(Bytes::EMPTY),
            has_bond: bond.is_some(),
            taken,
            hello,
            welcome,
        };
        self.desk.ask(seat, ask, bond.as_ref());
        self.asked = Some(ticket);
        None
    }

    /// Whether the door has said something. **After a right proof, everything is sealed from here on.**
    fn hear_the_door(&mut self) {
        let Some(seat) = self.seat else { return };
        if self.desk.must_end(seat) {
            self.end(Ended::Removed);
            return;
        }
        // The place for a reply belongs to the message that waits. The program answers it first.
        if self.message_waits || !self.sending.reply.is_empty() || !self.desk.has_reply(seat) {
            return;
        }
        let mut verified = Verified::nobody();
        let reply = self.desk.reply(seat, &mut verified);
        let (Some(reply), Some(ticket)) = (reply, self.asked.take()) else {
            return;
        };
        let answer = match reply.what {
            Said::Refused(reason) => self.connection.refuse(ticket, reason, reply.wait_ms),
            Said::Proved => {
                let proved = self.connection.proved(ticket, &mut verified).ok();
                self.joiner.only_sealed();
                // It would not hear that it is in, and could not count what follows.
                let phone = self.phone.as_ref();
                if !phone.is_some_and(|phone| phone.has_subscribed(&self.service.reply)) {
                    self.connection.end();
                }
                proved
            }
            Said::Continue => {
                let _ = self.write_reply(|connection, out| {
                    Ok::<_, Infallible>(connection.go_on(ticket, &reply.proof, out).ok())
                });
                return;
            }
            Said::Done => {
                let _ = self.write_reply(|connection, out| {
                    Ok::<_, Infallible>(connection.reply(ticket, &Done, out).ok())
                });
                return;
            }
        };
        if let Some(answer) = answer {
            say(&mut self.connection, &mut self.sending, &answer);
        }
    }

    /// To look at the connection itself, such as its timing. `None` after the end.
    pub fn phone(&self) -> Option<&Phone<'p>> {
        self.phone.as_ref()
    }

    /// For the functions of `auris-protocol` that need it, such as `Leases::take`.
    pub fn connection(&mut self) -> &mut Connection {
        &mut self.connection
    }

    /// Whether [`answer`](Self::answer) and [`write`](Self::write) take something now. That is so right after
    /// [`receive`](Self::receive) has given a request, and after [`Next::Sent`]. At other times there may be none,
    /// for example because an answer of the session itself still waits.
    pub fn has_room(&self) -> bool {
        self.takes_more() && !self.message_waits && self.sending.reply.is_empty()
    }

    fn takes_more(&self) -> bool {
        self.phone.is_some() && !self.event_is_next
    }

    /// Without a proof, there will never be room, so nothing tells the program when there is.
    fn will_have_room(&self) -> bool {
        self.phone.is_some() && self.connection.is_proved()
    }

    /// Sends a short answer, with the next call of [`next`](Self::next). Says whether there was room. Right after
    /// [`receive`](Self::receive) has given a request, there always is. At other times, try again after [`Next::Sent`].
    pub fn answer(&mut self, answer: &Answer) -> bool {
        let room = self.has_room();
        if room {
            say(&mut self.connection, &mut self.sending, answer);
        }
        self.tell_when_sent = true;
        room
    }

    /// Sends a reply, a record of the state or the end of a lease, with the next call of
    /// [`next`](Self::next). `write` gets the connection and room for the message, and gives the message.
    /// It is not called if there is no room, or if the phone has proved nothing. Says whether there is a
    /// message. Right after [`receive`](Self::receive) has given a request, there always is room. At other times, try again
    /// after [`Next::Sent`]. For a phone without a proof, that does not come.
    pub fn write<E>(
        &mut self,
        write: impl for<'b> FnOnce(&mut Connection, &'b mut [u8]) -> Result<Option<&'b [u8]>, E>,
    ) -> Result<bool, E> {
        let room = self.has_room();
        let written = room && self.connection.is_proved() && self.write_reply(write)?;
        self.tell_when_sent |= written || !room && self.will_have_room();
        Ok(written)
    }

    fn write_reply<E>(
        &mut self,
        write: impl for<'b> FnOnce(&mut Connection, &'b mut [u8]) -> Result<Option<&'b [u8]>, E>,
    ) -> Result<bool, E> {
        let listens = self.listens(Line::Reply);
        let (connection, reply) = (&mut self.connection, &mut self.sending.reply);
        reply.write(connection, Characteristic::Reply, listens, write)
    }

    fn listens(&self, line: Line) -> bool {
        self.phone.as_ref().is_some_and(|phone| match line {
            Line::Reply => phone.has_subscribed(&self.service.reply),
            Line::Telemetry => phone.has_subscribed(&self.service.telemetry),
        })
    }

    /// The same for telemetry, which has a place of its own. So a reply never waits behind it.
    ///
    /// If the phone stops to listen in the middle of a reading, that one waits, and nothing newer goes out before it. It
    /// leaves with the first call after the phone listens again.
    pub fn telemetry<E>(
        &mut self,
        write: impl for<'b> FnOnce(&mut Connection, &'b mut [u8]) -> Result<Option<&'b [u8]>, E>,
    ) -> Result<bool, E> {
        let listens = self.listens(Line::Telemetry);
        let telemetry = &mut self.sending.telemetry;
        if telemetry.is_held() {
            if !listens {
                return Ok(false);
            }
            telemetry.release();
        }
        let room = self.takes_more() && self.sending.telemetry.is_empty();
        let (connection, telemetry) = (&mut self.connection, &mut self.sending.telemetry);
        let written = room
            && connection.is_proved()
            && telemetry.write(connection, Characteristic::Telemetry, listens, write)?;
        self.tell_when_sent |= written || !room && self.will_have_room();
        Ok(written)
    }

    /// `None` while the door works on a question. It may be storing this phone, and if the connection ended then, a first
    /// phone would be an owner whose app does not know that. No phone can stay with that: the door ends a proof after 10
    /// seconds, and after its answer the limit counts again.
    fn deadline(&self) -> Option<Instant> {
        let is_open = !self.connection.is_proved() && self.asked.is_none();
        is_open.then(|| self.progress.since + self.progress.stage.limit())
    }

    /// **The one place where a connection ends**, whatever the reason was. Both directions of the sealing end with it, and
    /// everything that was secret is cleared.
    fn end(&mut self, ended: Ended) {
        self.connection.end();
        self.joiner.clear();
        self.message_waits = false;
        self.sending.clear();
        self.asked = None;
        if let Some(seat) = self.seat.take() {
            self.desk.leave(seat);
        }
        // An event holds on to the connection too.
        self.event = None;
        if self.phone.take().is_some() {
            self.ended = ended;
        }
    }

    /// Takes a frame. Gives the write back if it is to another service.
    async fn take(&mut self, write: Write<'p>) -> Option<Write<'p>> {
        let Some(frame) = write.get(&self.service.request) else {
            return Some(write);
        };
        // Without encryption, the host would not have let it through.
        self.progress.reached(Stage::Hello);
        // Nobody would hear the answer. For Hello that would be Welcome, which comes only once.
        let listens = self.phone.as_ref()?.has_subscribed(&self.service.reply);
        if listens {
            match self.joiner.put(&frame, Instant::now().as_millis() as u32) {
                Ok(None) => {}
                Ok(Some(_)) => {
                    if self.connection.is_sealed()
                        && let Some(sealed) = self.joiner.message_mut()
                        && self.connection.open(sealed).is_err()
                    {
                        self.end(Ended::Broken);
                        return None;
                    }
                    self.message_waits = true;
                }
                // The rest of a sealed message is lost, and with it the count.
                Err(_) if self.connection.is_sealed() => {
                    self.end(Ended::Broken);
                    return None;
                }
                Err(refusal) => {
                    say(&mut self.connection, &mut self.sending, &refusal.answer());
                }
            }
        }
        let tell = async {
            match listens {
                true => write.accept().await,
                false => write.refuse_without_subscription().await,
            }
        };
        // The door waits for the end of a removed phone, so this may not wait for the phone then.
        let must_end = async {
            match self.seat {
                Some(seat) => self.desk.wait_for_end(seat).await,
                None => pending().await,
            }
        };
        let stuck = Instant::now() + sending::LIMIT;
        let end = self.deadline().map_or(stuck, |end| end.min(stuck));
        if let Either3::Second(()) = select3(tell, Timer::at(end), must_end).await
            && end == stuck
        {
            self.end(Ended::Stuck);
        }
        None
    }

    /// Sends everything that waits to be sent, and waits for one event.
    async fn wait_for_event(&mut self) {
        match self.wait().await {
            Ok(()) => {}
            Err(Failed::Stuck) => self.end(Ended::Stuck),
            Err(Failed::Lost) => self.end(Ended::Broken),
        }
    }

    async fn wait(&mut self) -> Result<(), Failed> {
        let deadline = self.deadline();
        let Self {
            service,
            phone: Some(phone),
            event,
            sending,
            tell_when_sent,
            desk,
            seat,
            ..
        } = self
        else {
            return Ok(());
        };
        let seat = *seat;
        let has_event = event.is_some();
        let mut late = pin!(async {
            match deadline {
                Some(end) => Timer::at(end).await,
                None => pending().await,
            }
        });
        let mut late = pin!(async {
            let door = async {
                match seat {
                    Some(seat) => desk.wait(seat).await,
                    None => pending().await,
                }
            };
            select(&mut late, door).await;
        });
        let mut next = pin!(async {
            // The event stays until its turn comes, and only the end is more urgent.
            if has_event {
                phone.has_ended().await;
            }
            phone.next().await
        });
        let notify = async |line, frame: &Frame| {
            let value = match line {
                Line::Reply => &service.reply,
                Line::Telemetry => &service.telemetry,
            };
            phone.notify(value, frame).await.map_err(drop)
        };
        let send = pin!(sending.send(|| phone.longest(), notify));
        match select3(&mut next, send, &mut late).await {
            Either3::First(new) => *event = Some(new),
            Either3::Second(Ok(())) => {
                if !has_event
                    && !*tell_when_sent
                    && !seat.is_some_and(|seat| desk.has_reply(seat))
                    && let Either::First(new) = select(next, late).await
                {
                    *event = Some(new);
                }
            }
            Either3::Second(failed) => return failed,
            Either3::Third(()) => {}
        }
        Ok(())
    }
}

/// Dropping a session ends its connection. [`Shared`] hears of that only later, see [`Shared::next`].
impl Drop for Session<'_, '_> {
    fn drop(&mut self) {
        self.end(Ended::Disconnected(Left::UNKNOWN));
    }
}

/// Sends an answer of the session itself. It is sealed after the proof, like everything.
///
/// It never replaces one that waits: that one is sealed and counted, so the app could not open the next one.
fn say(connection: &mut Connection, sending: &mut Sending, answer: &Answer) {
    let has_room = sending.reply.is_empty();
    debug_assert!(has_room, "an answer waits already");
    if !has_room {
        return;
    }
    let on = Characteristic::Reply;
    let _ = sending.reply.write(connection, on, true, |_, out| {
        Ok::<_, Infallible>(copy(out, answer))
    });
}

fn copy<'b>(out: &'b mut [u8], message: &[u8]) -> Option<&'b [u8]> {
    let out = out.get_mut(..message.len())?;
    out.copy_from_slice(message);
    Some(out)
}

#[cfg(test)]
mod tests;
