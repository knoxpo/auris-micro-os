//! The requests of one phone, from Hello to the reply.

use core::num::NonZeroU32;
use core::ops::Deref;

use crate::auris::{Hello, Prove, Reason, Refused, Request, Role, Take, VERSION, Welcome};
use crate::limits::{BUSY_MS, MESSAGE, OPEN};
use crate::message::{HEADER, Header, Message, Requests};
use crate::wire::{Encode, Failed, Reader, Wrong};

/// Shows that the phone at the other end has proved who it is. **No program can make one.** The code that
/// checks the label code, or the key from an earlier proof, is in `auris-pairing`, and no outside expert
/// has reviewed it. The messages do not pass a proof on to it yet. Once they do, only a proof that it
/// found right will give one of these. Until then, a device refuses every request but Hello.
#[derive(Debug)]
pub struct Verified(Role);

impl Verified {
    /// A role without any proof. Only the tests of this package have this.
    #[cfg(test)]
    pub(crate) fn without_proof_in_a_test(role: Role) -> Self {
        assert_ne!(role, Role::None);
        Self(role)
    }
}

/// A short message that is ready to be sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer {
    bytes: [u8; Welcome::MOST],
    length: usize,
}

impl Answer {
    fn new(header: Header, fields: &impl Encode) -> Self {
        const { assert!(Refused::MOST <= Welcome::MOST) };
        let mut bytes = [0; Welcome::MOST];
        let length = header.write(fields, &mut bytes).map_or(0, <[u8]>::len);
        Self { bytes, length }
    }

    /// `reason` is a [`Reason`], or one of the product from 128 up.
    pub fn refused(group: u8, number: u16, reason: u8, wait_ms: u32) -> Self {
        let header = Header {
            group,
            kind: Refused::KIND,
            number,
        };
        let wait = wait_ms;
        Self::new(header, &Refused { reason, wait })
    }
}

impl Deref for Answer {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}

/// The right to answer one request, once.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "the phone waits for an answer"]
pub struct Ticket {
    pub(crate) connection: u32,
    group: u8,
    number: u16,
    reply: u8,
    /// The number of the lease that the command came under, if it needs one.
    pub(crate) lease: Option<NonZeroU32>,
}

/// What a message of the phone was.
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub enum Received<'a, C> {
    /// Nothing for the program. Send this back.
    Answer(Answer),
    /// A request to Auris that this phone may make. Never `Hello` or `Prove`.
    Auris(Ticket, Request<'a>),
    /// A command of the product that this phone may give.
    Product(Ticket, C),
}

/// Why a message was not written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The request came over an earlier connection.
    Gone,
    /// This message does not answer that request.
    WrongReply,
    /// It is larger than the buffer, or than the phone takes.
    TooLarge,
    /// A value breaks a limit of the schema.
    Limit,
    /// This phone may not see it: it has proved nothing, or has another version.
    NotAllowed,
}

/// A reply that was not written. The request still waits, so refuse it with the ticket.
#[derive(Debug, PartialEq, Eq)]
pub struct NotSent {
    pub why: Why,
    pub ticket: Ticket,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Agreed {
    NoHello,
    /// Another major version of the protocol. Only Hello works.
    Nothing,
    /// Another major version of the product's messages.
    OnlyAuris,
    All,
}

/// One connected phone. A new connection needs a new one of these.
pub struct Connection {
    id: u32,
    /// The versions of the product's messages.
    schema: [u8; 2],
    remembered: Role,
    agreed: Agreed,
    role: Role,
    /// The largest message that the phone takes.
    largest: usize,
    /// The numbers of the requests that wait for their answer. 0 is a free place.
    open: [u16; OPEN],
}

impl Connection {
    /// `id` is a number that no other connection since the start had. `schema` is the `VERSION` of
    /// the product's messages. `remembered` is the role that this phone had the last time. The phone
    /// is told, but it allows nothing.
    pub fn new(id: u32, schema: [u8; 2], remembered: Role) -> Self {
        Self {
            id,
            schema,
            remembered,
            agreed: Agreed::NoHello,
            role: Role::None,
            largest: 0,
            open: [0; OPEN],
        }
    }

    /// The `id` from [`new`](Self::new).
    pub fn id(&self) -> u32 {
        self.id
    }

    /// Lets the phone do what its role allows, until the connection ends.
    pub fn verify(&mut self, proof: Verified) {
        self.role = proof.0;
    }

    /// Whether the phone has proved who it is. Without that, it gets nothing but Welcome and refusals.
    pub fn is_proved(&self) -> bool {
        self.role != Role::None
    }

    /// Checks one message of the phone, in this order: length, header and number, version, group
    /// and kind, Hello and proof, role, fields, lease, room for a request that waits. The first that
    /// fails decides the answer.
    ///
    /// `Take` can keep another phone from a lease. So it is only for a phone that could use the lease: one
    /// that knows the commands of the product, and whose role allows one of those that need it.
    ///
    /// `holds` gives the number of the lease of a scope if this phone holds it, with
    /// [`Leases::holds`](crate::Leases::holds). A product without leases passes `|_| None`.
    pub fn receive<'a, C: Requests<'a>>(
        &mut self,
        message: &'a [u8],
        holds: impl FnOnce(u8) -> Option<NonZeroU32>,
    ) -> Received<'a, C> {
        let Some((header, fields)) = Header::split(message) else {
            return Received::Answer(Answer::refused(0, 0, Reason::Malformed.into(), 0));
        };
        let checked = if message.len() > MESSAGE {
            Err(Reason::TooLarge)
        } else {
            self.check(header, fields, holds)
        };
        checked.unwrap_or_else(|reason| {
            let wait = if reason == Reason::Busy { BUSY_MS } else { 0 };
            let Header { group, number, .. } = header;
            Received::Answer(Answer::refused(group, number, reason.into(), wait))
        })
    }

    fn check<'a, C: Requests<'a>>(
        &mut self,
        header: Header,
        fields: &'a [u8],
        holds: impl FnOnce(u8) -> Option<NonZeroU32>,
    ) -> Result<Received<'a, C>, Reason> {
        let Header {
            group,
            kind,
            number,
        } = header;
        // 0 stands for a free place, so it is not looked for there.
        if number == 0 || self.open.contains(&number) {
            return Err(Reason::Malformed);
        }
        if (group, kind) == (Hello::GROUP, Hello::KIND) {
            return self.hello(number, fields).map(Received::Answer);
        }
        let product = matches!(group, 0x40..=0x42);
        let take = (group, kind) == (Take::GROUP, Take::KIND);
        match self.agreed {
            Agreed::Nothing => return Err(Reason::Version),
            Agreed::OnlyAuris if product || take => return Err(Reason::Version),
            _ => {}
        }
        let rule = if product {
            C::rule(group, kind)
        } else {
            Request::rule(group, kind)
        };
        let rule = rule.ok_or(Reason::Unknown)?;
        if self.agreed == Agreed::NoHello {
            return Err(Reason::NotProved);
        }
        // The proof is not built, so it is a kind that this device does not know.
        if (group, kind) == (Prove::GROUP, Prove::KIND) {
            return Err(Reason::Unknown);
        }
        if !self.is_proved() {
            return Err(Reason::NotProved);
        }
        if (self.role as u8) < rule.role as u8 {
            return Err(Reason::NotAllowed);
        }
        let held = rule.lease.map(holds);
        let ticket = Ticket {
            connection: self.id,
            group,
            number,
            reply: rule.reply,
            lease: held.flatten(),
        };
        let from = &mut Reader::new(fields);
        let received = if product {
            C::read(group, kind, from).map(|command| Received::Product(ticket, command))
        } else {
            Request::read(group, kind, from).map(|request| Received::Auris(ticket, request))
        }?;
        // Only now, because wrong fields come first.
        if let Received::Auris(_, Request::Take(take)) = &received
            && least_role::<C>(take.scope).is_some_and(|least| (self.role as u8) < least)
        {
            return Err(Reason::NotAllowed);
        }
        if held == Some(None) {
            return Err(Reason::NeedsLease);
        }
        let free = self.open.iter_mut().find(|open| **open == 0);
        *free.ok_or(Reason::Busy)? = number;
        Ok(received)
    }

    /// The first Hello with the right major version counts. After another one, the phone may try
    /// again.
    fn hello(&mut self, number: u16, fields: &[u8]) -> Result<Answer, Reason> {
        if matches!(self.agreed, Agreed::OnlyAuris | Agreed::All) {
            return Err(Reason::NotNow);
        }
        // Only these bytes are the same in every major version.
        let mut from = Reader::new(fields);
        let protocol: [u8; 2] = from.value()?;
        let schema: [u8; 2] = from.value()?;
        if protocol[0] != VERSION[0] {
            self.agreed = Agreed::Nothing;
        } else {
            let hello: Hello = Reader::new(fields).value()?;
            self.largest = hello.largest.into();
            self.agreed = if schema[0] == self.schema[0] {
                Agreed::All
            } else {
                Agreed::OnlyAuris
            };
        }
        let header = Header {
            group: Welcome::GROUP,
            kind: Welcome::KIND,
            number,
        };
        let welcome = Welcome {
            protocol: VERSION,
            schema: self.schema,
            largest: MESSAGE as u16,
            remembered: self.remembered,
        };
        Ok(Answer::new(header, &welcome))
    }

    fn is_open(&self, ticket: &Ticket) -> bool {
        ticket.connection == self.id && self.open.contains(&ticket.number)
    }

    fn close(&mut self, ticket: &Ticket) {
        for open in &mut self.open {
            if *open == ticket.number {
                *open = 0;
            }
        }
    }

    fn write<'b>(
        &self,
        header: Header,
        fields: &impl Encode,
        out: &'b mut [u8],
    ) -> Result<&'b [u8], Why> {
        let room = out.len().min(self.largest).min(MESSAGE);
        Ok(header.write(fields, &mut out[..room])?)
    }

    /// The reply to a request, if it is a short one. `None` if the connection is gone.
    pub(crate) fn answer<M: Message>(&mut self, ticket: Ticket, reply: &M) -> Option<Answer> {
        const { assert!(M::MOST <= Welcome::MOST) };
        if !self.is_open(&ticket) || (M::GROUP, M::KIND) != (ticket.group, ticket.reply) {
            return None;
        }
        self.close(&ticket);
        let header = Header {
            group: M::GROUP,
            kind: M::KIND,
            number: ticket.number,
        };
        Some(Answer::new(header, reply))
    }

    /// Writes the reply to a request into `out`.
    pub fn reply<'b, M: Message>(
        &mut self,
        ticket: Ticket,
        reply: &M,
        out: &'b mut [u8],
    ) -> Result<&'b [u8], NotSent> {
        let header = Header {
            group: ticket.group,
            kind: ticket.reply,
            number: ticket.number,
        };
        let written = if !self.is_open(&ticket) {
            Err(Why::Gone)
        } else if (M::GROUP, M::KIND) != (header.group, header.kind) {
            Err(Why::WrongReply)
        } else {
            self.write(header, reply, out)
        };
        match written {
            Ok(message) => {
                self.close(&ticket);
                Ok(message)
            }
            Err(why) => Err(NotSent { why, ticket }),
        }
    }

    /// Says no to a request. `reason` is a [`Reason`], or one of the product from 128 up. A
    /// `wait_ms` of 0 means that time alone does not help. `None` if the connection is gone.
    pub fn refuse(
        &mut self,
        ticket: Ticket,
        reason: impl Into<u8>,
        wait_ms: u32,
    ) -> Option<Answer> {
        if !self.is_open(&ticket) {
            return None;
        }
        self.close(&ticket);
        let Ticket { group, number, .. } = ticket;
        Some(Answer::refused(group, number, reason.into(), wait_ms))
    }

    /// Whether the phone may get messages of this group that nobody asked for.
    fn may_hear(&self, group: u8) -> bool {
        let agreed = match self.agreed {
            Agreed::All => true,
            Agreed::OnlyAuris => group < 0x40,
            Agreed::NoHello | Agreed::Nothing => false,
        };
        agreed && self.is_proved()
    }

    /// Whether the phone may see state and telemetry.
    pub(crate) fn sees_product(&self) -> bool {
        self.may_hear(0x41)
    }

    /// Writes a message that nobody asked for, such as the end of a lease. [`State`](crate::State) and
    /// [`Readings`](crate::Readings) do this for records and telemetry.
    pub fn tell<'b, M: Message>(&self, message: &M, out: &'b mut [u8]) -> Result<&'b [u8], Why> {
        self.tell_fields(M::GROUP, M::KIND, message, out)
    }

    pub(crate) fn tell_fields<'b>(
        &self,
        group: u8,
        kind: u8,
        fields: &impl Encode,
        out: &'b mut [u8],
    ) -> Result<&'b [u8], Why> {
        if !self.may_hear(group) {
            return Err(Why::NotAllowed);
        }
        let number = 0;
        let header = Header {
            group,
            kind,
            number,
        };
        self.write(header, fields, out)
    }
}

/// The lowest role that can give a command under this lease. `None` if no command needs it.
fn least_role<'a, C: Requests<'a>>(scope: u8) -> Option<u8> {
    let rules = (1..=127).filter_map(|kind| C::rule(0x40, kind));
    let of_scope = rules.filter(|rule| rule.lease == Some(scope));
    of_scope.map(|rule| rule.role as u8).min()
}

impl From<Failed> for Why {
    fn from(failed: Failed) -> Self {
        match failed {
            Failed::NoRoom => Self::TooLarge,
            Failed::Limit => Self::Limit,
        }
    }
}

impl From<Wrong> for Reason {
    fn from(wrong: Wrong) -> Self {
        match wrong {
            Wrong::Malformed => Self::Malformed,
            Wrong::OutOfRange => Self::OutOfRange,
        }
    }
}

const _: () = assert!(HEADER + 6 == Hello::MOST);
