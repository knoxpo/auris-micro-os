//! Carries the messages of `auris-protocol` over Bluetooth. Programs use it as `auris::connect`.
//!
//! [`Connect`] is the Bluetooth service, for a device with `#[bluetooth::device]`. A [`Session`] is one
//! connected phone. It joins and cuts frames, answers what needs no program, sends in the right order, and
//! disconnects a phone that takes too long.
//!
//! **No phone can do anything but say Hello yet.** Everything else needs a proof of the label code or of
//! the key from it. `auris-pairing` can check both, but the messages do not reach it yet. So a phone gets Welcome and refusals, and after at most 95 seconds the device ends
//! the connection. If the phone does not confirm that, it keeps its place for up to 32 seconds more.
//!
//! This package is apart from `auris-protocol` because it needs Bluetooth and a clock, and that one needs
//! neither.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod sending;

use core::{cell::Cell, future::pending, mem, num::NonZeroU32, pin::pin};

use auris_bluetooth_device::{AsGatt, Builder, Event, Phone, Reason, Service, Uuid, Value, Write};
pub use auris_protocol as protocol;
use auris_protocol::{
    Answer, Connection, Header, Joiner, MAX_FRAME, Message, Received, Requests, Ticket,
    auris::{Request, Role, Welcome},
    limits,
};
use embassy_futures::select::{Either, Either3, select, select3};
use embassy_time::{Duration, Instant, Timer};

use sending::{Line, Outbox, Sending, Stuck};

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
    pub fn session<'p>(&self, phone: Phone<'p>, schema: [u8; 2]) -> Session<'_, 'p> {
        self.connections.update(|n| n.wrapping_add(1));
        Session {
            service: self,
            phone: Some(phone),
            // Nobody is remembered, because no keys are stored yet.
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
    /// It has not proved the label code yet. No phone can, so every phone ends here.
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
    Disconnected(Reason),
    /// The phone took too long in this stage, so the device has disconnected it.
    TooSlow(Stage),
    /// The phone took nothing for 4 seconds, or asked more and more without waiting for the answers. So the
    /// device has disconnected it. This also comes if a frame could not be sent for 5 seconds, for example because
    /// the device has no memory for packets.
    ///
    /// It can also be a good phone: one that meets the device only every 2 seconds has no reserve in the 4 seconds, and
    /// goes if one packet is lost on the air.
    Stuck,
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
/// The program calls [`next`](Self::next) again and again. Everything is sent in there, and there the time
/// limits are measured.
///
/// If the program always has something to send, that and what the phone writes take turns.
///
/// A phone that takes no packets has to go after 4 seconds. It does not keep the others waiting, if the controller has
/// at least 3 places for each phone.
pub struct Session<'c, 'p> {
    service: &'c Connect,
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
            // Also for a phone that never stops writing.
            if self.deadline().is_some_and(|end| Instant::now() >= end) {
                self.end(Ended::TooSlow(self.progress.stage));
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
                    Some(Event::Disconnected(Reason::STUCK)) => self.end(Ended::Stuck),
                    Some(Event::Disconnected(reason)) => self.end(Ended::Disconnected(reason)),
                    Some(Event::Paired) => self.progress.reached(Stage::Hello),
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
    /// on its way. Today that is always so, because no phone has a role.
    ///
    /// `holds` gives the number of the lease of a scope, if this phone holds it. A product without leases
    /// passes `|_| None`.
    pub fn receive<'s, C: Requests<'s>>(
        &'s mut self,
        holds: impl FnOnce(u8) -> Option<NonZeroU32>,
    ) -> Option<Asked<'s, C>> {
        if !mem::take(&mut self.message_waits) {
            return None;
        }
        let message = self.joiner.message()?;
        match self.connection.receive(message, holds) {
            Received::Auris(ticket, request) => Some(Asked::Auris(ticket, request)),
            Received::Product(ticket, command) => Some(Asked::Product(ticket, command)),
            Received::Answer(answer) => {
                let header = Header::split(&answer).map(|(h, _)| (h.group, h.kind));
                self.sending.reply.put(&answer);
                if header == Some((Welcome::GROUP, Welcome::KIND)) {
                    self.progress.reached(Stage::Proof);
                }
                None
            }
        }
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

    /// Sends a short answer, with the next call of [`next`](Self::next). Says whether there was room. If not,
    /// try again after [`Next::Sent`].
    pub fn answer(&mut self, answer: &Answer) -> bool {
        let room = self.has_room();
        if room {
            self.sending.reply.put(answer);
        }
        self.tell_when_sent = true;
        room
    }

    /// Sends a reply, a record of the state or the end of a lease, with the next call of
    /// [`next`](Self::next). `write` gets the connection and room for the message, and gives the message.
    /// It is not called if there is no room, or if the phone has proved nothing. Says whether there is a
    /// message. If there was no room, try again after [`Next::Sent`]. For a phone without a proof, that does
    /// not come.
    pub fn write<E>(
        &mut self,
        write: impl for<'b> FnOnce(&mut Connection, &'b mut [u8]) -> Result<Option<&'b [u8]>, E>,
    ) -> Result<bool, E> {
        let room = self.has_room();
        let to = room.then_some(&mut self.sending.reply);
        let written = write_to(to, &mut self.connection, write)?;
        self.tell_when_sent |= written || !room && self.will_have_room();
        Ok(written)
    }

    /// The same for telemetry, which has a place of its own. So a reply never waits behind it.
    pub fn telemetry<E>(
        &mut self,
        write: impl for<'b> FnOnce(&mut Connection, &'b mut [u8]) -> Result<Option<&'b [u8]>, E>,
    ) -> Result<bool, E> {
        let room = self.takes_more() && self.sending.telemetry.is_empty();
        let to = room.then_some(&mut self.sending.telemetry);
        let written = write_to(to, &mut self.connection, write)?;
        self.tell_when_sent |= written || !room && self.will_have_room();
        Ok(written)
    }

    fn deadline(&self) -> Option<Instant> {
        (!self.connection.is_proved()).then(|| self.progress.since + self.progress.stage.limit())
    }

    fn end(&mut self, ended: Ended) {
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
                Ok(message) => self.message_waits = message.is_some(),
                Err(refusal) => self.sending.reply.put(&refusal.answer()),
            }
        }
        let tell = async {
            match listens {
                true => write.accept().await,
                false => write.refuse_without_subscription().await,
            }
        };
        let stuck = Instant::now() + sending::LIMIT;
        let end = self.deadline().map_or(stuck, |end| end.min(stuck));
        if let Either::Second(()) = select(tell, Timer::at(end)).await
            && end == stuck
        {
            self.end(Ended::Stuck);
        }
        None
    }

    /// Sends everything that waits to be sent, and waits for one event.
    async fn wait_for_event(&mut self) {
        if self.wait().await.is_err() {
            self.end(Ended::Stuck);
        }
    }

    async fn wait(&mut self) -> Result<(), Stuck> {
        let deadline = self.deadline();
        let Self {
            service,
            phone: Some(phone),
            event,
            sending,
            tell_when_sent,
            ..
        } = self
        else {
            return Ok(());
        };
        let has_event = event.is_some();
        let mut late = pin!(async {
            match deadline {
                Some(end) => Timer::at(end).await,
                None => pending().await,
            }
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
                    && let Either::First(new) = select(next, late).await
                {
                    *event = Some(new);
                }
            }
            Either3::Second(stuck) => return stuck,
            Either3::Third(()) => {}
        }
        Ok(())
    }
}

/// **A phone without a proof gets nothing from the program**, whatever that would write.
fn write_to<const N: usize, E>(
    to: Option<&mut Outbox<N>>,
    connection: &mut Connection,
    write: impl for<'b> FnOnce(&mut Connection, &'b mut [u8]) -> Result<Option<&'b [u8]>, E>,
) -> Result<bool, E> {
    match to {
        Some(to) if connection.is_proved() => to.write(|out| write(connection, out)),
        _ => Ok(false),
    }
}

#[cfg(test)]
mod tests;
