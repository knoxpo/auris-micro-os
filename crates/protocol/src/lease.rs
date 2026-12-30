//! Which phone may steer what, and for how long.

use core::num::NonZeroU32;

use crate::auris::{Given, Reason, Release, Released, Take};
use crate::connection::{Answer, Connection, Ticket};
use crate::limits::{BUSY_MS, TURN_MS};

/// The leases of a device. `messages::LEASES` has the scopes of a schema.
///
/// Nobody can take a lease away from the phone that holds it. It ends when that phone releases it, when its
/// time is up, or with the connection. **Bring what it controls into its safe state each time
/// [`next_end`](Self::next_end) names it**, and do not switch it on again for a new lease. Until the program
/// has heard of an end, nobody gets that lease.
///
/// A phone can renew its lease until another one asks for it. From then on, the lease ends at its time, and
/// the other phone has the next turn. The turn is lost if that phone disconnects, sends `Release`, or does
/// not ask again within [`TURN_MS`] after the wait that it was told.
///
/// `now_ms` is any clock that wraps at 32 bits. If two tasks use the same `Leases`, one may come with a
/// time that is a little older than that of the other. Up to a minute, this ends no lease.
pub struct Leases<const SCOPES: usize> {
    limit_ms: u16,
    /// The number of the last lease that was given.
    given: NonZeroU32,
    scopes: [Scope; SCOPES],
}

#[derive(Clone, Copy)]
struct Scope {
    id: u8,
    lease: Lease,
    /// The phone that asked while another one held the lease. Only the first one, until it has its turn.
    next: Option<Next>,
}

#[derive(Clone, Copy)]
struct Next {
    connection: u32,
    since_ms: u32,
    /// What the phone was told. Nobody else gets the lease for this time and [`TURN_MS`] more, so its turn
    /// always ends after the lease that is held.
    wait_ms: u16,
}

impl Next {
    /// How long its turn still lasts.
    fn left(&self, now_ms: u32) -> Option<u32> {
        left(self.since_ms, u32::from(self.wait_ms) + TURN_MS, now_ms)
    }
}

/// A time that lies at most this much before the start of a lease is an older one. Any other is a later
/// one, so that a lease is over if nobody asked for weeks.
const OLDER_MS: u32 = u16::MAX as u32;

/// What is left of a time that began at `since_ms`. `None` if it is over.
fn left(since_ms: u32, time_ms: u32, now_ms: u32) -> Option<u32> {
    let older = since_ms.wrapping_sub(now_ms) <= OLDER_MS;
    let gone = if older {
        0
    } else {
        now_ms.wrapping_sub(since_ms)
    };
    time_ms.checked_sub(gone).filter(|left| *left > 0)
}

#[derive(Clone, Copy)]
enum Lease {
    Free,
    Held {
        connection: u32,
        /// Another one for each lease, but the same after it was renewed.
        number: NonZeroU32,
        since_ms: u32,
        time_ms: u16,
    },
    /// The program does not know yet.
    Ended(End),
}

/// A lease that has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use = "what the lease controls has to become safe"]
pub struct End {
    pub scope: u8,
    /// The `id` of the connection that held it.
    pub connection: u32,
    pub by: EndedBy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndedBy {
    /// The phone gave it back.
    Release,
    /// The time is up. If the phone is still connected, tell it with `Ended`.
    Time,
    /// The connection is gone.
    Connection,
}

impl Lease {
    /// How long it still lasts, if it is held.
    fn left(&self, now_ms: u32) -> Option<u32> {
        match *self {
            Self::Held {
                since_ms, time_ms, ..
            } => left(since_ms, time_ms.into(), now_ms),
            _ => None,
        }
    }

    fn is_held_by(&self, id: u32) -> bool {
        self.number_for(id).is_some()
    }

    /// The number of the lease, if this connection holds it.
    fn number_for(&self, id: u32) -> Option<NonZeroU32> {
        match *self {
            Self::Held {
                connection, number, ..
            } if connection == id => Some(number),
            _ => None,
        }
    }
}

impl<const SCOPES: usize> Leases<SCOPES> {
    /// `limit_ms` is the longest time that a phone gets. `limits::LEASE_MS` is the one of the proposal.
    pub const fn new(scopes: [u8; SCOPES], limit_ms: u16) -> Self {
        let none = Scope {
            id: 0,
            lease: Lease::Free,
            next: None,
        };
        let mut all = [none; SCOPES];
        let mut at = 0;
        while at < SCOPES {
            all[at].id = scopes[at];
            at += 1;
        }
        Self {
            limit_ms,
            given: NonZeroU32::MAX,
            scopes: all,
        }
    }

    /// The number of the lease if this connection holds it now, for [`Connection::receive`].
    pub fn holds(&self, connection: u32, scope: u8, now_ms: u32) -> Option<NonZeroU32> {
        let Scope { lease, .. } = self.scopes.iter().find(|s| s.id == scope)?;
        lease.left(now_ms)?;
        lease.number_for(connection)
    }

    /// Whether the command of this ticket may still be done. **Ask right before doing a command that
    /// waited in a queue**, because its lease may have ended since it came. A new lease of the same phone
    /// does not count for it.
    pub fn allow(&self, ticket: &Ticket, now_ms: u32) -> bool {
        let (id, number) = (ticket.connection, ticket.lease);
        let mut all = self.scopes.iter().map(|scope| &scope.lease);
        number.is_none()
            || all.any(|lease| lease.number_for(id) == number && lease.left(now_ms).is_some())
    }

    /// Ends every lease whose time is up, and every turn that nobody used.
    fn expire(&mut self, now_ms: u32) {
        self.end_if(EndedBy::Time, |lease| lease.left(now_ms).is_none());
        for Scope { lease, next, .. } in &mut self.scopes {
            // While the program does not know of the end, the turn has not begun.
            if matches!(lease, Lease::Free) {
                *next = next.filter(|next| next.left(now_ms).is_some());
            }
        }
    }

    fn end_if(&mut self, by: EndedBy, ends: impl Fn(&Lease) -> bool) {
        for Scope { id, lease, .. } in &mut self.scopes {
            if let Lease::Held { connection, .. } = *lease
                && ends(lease)
            {
                *lease = Lease::Ended(End {
                    scope: *id,
                    connection,
                    by,
                });
            }
        }
    }

    /// Answers `Take`. The same phone renews its lease like this. The time begins anew, and is what the
    /// phone asked for, up to the limit.
    ///
    /// If another phone holds the lease, or has the next turn, the answer is `LeaseTaken` with the time until
    /// this phone should ask again. **The phone that holds the lease gets the same answer once another one has
    /// asked.** It still holds the lease then, for the time in the answer.
    pub fn take(
        &mut self,
        phone: &mut Connection,
        ticket: Ticket,
        take: &Take,
        now_ms: u32,
    ) -> Option<Answer> {
        self.expire(now_ms);
        let connection = phone.id();
        let time_ms = take.time.min(self.limit_ms);
        let mut all = self.scopes.iter_mut();
        let Some(Scope { id, lease, next }) = all.find(|s| s.id == take.scope && time_ms > 0)
        else {
            return phone.refuse(ticket, Reason::OutOfRange, 0);
        };
        let other = next.filter(|next| next.connection != connection);
        match lease {
            Lease::Ended(_) => return phone.refuse(ticket, Reason::Busy, BUSY_MS),
            Lease::Held { .. } => {
                let left = lease.left(now_ms).unwrap_or(0);
                if !lease.is_held_by(connection) {
                    let answer = phone.refuse(ticket, Reason::LeaseTaken, left)?;
                    next.get_or_insert(Next {
                        connection,
                        since_ms: now_ms,
                        // It fits, because it is a part of `time_ms`.
                        wait_ms: left as u16,
                    });
                    return Some(answer);
                }
                if other.is_some() {
                    return phone.refuse(ticket, Reason::LeaseTaken, left);
                }
            }
            Lease::Free => {
                if let Some(other) = other {
                    let left = other.left(now_ms).unwrap_or(0);
                    return phone.refuse(ticket, Reason::LeaseTaken, left);
                }
            }
        }
        let (scope, time) = (*id, time_ms);
        let answer = phone.answer(ticket, &Given { scope, time })?;
        let number = lease.number_for(connection).unwrap_or_else(|| {
            self.given = self.given.checked_add(1).unwrap_or(NonZeroU32::MIN);
            self.given
        });
        *lease = Lease::Held {
            connection,
            number,
            since_ms: now_ms,
            time_ms,
        };
        *next = None;
        Some(answer)
    }

    /// Answers `Release`. A phone that does not hold the lease gets the same answer, so that it can ask again
    /// after a lost reply. If it had the next turn, it gives that up. Otherwise nothing changes.
    pub fn release(
        &mut self,
        phone: &mut Connection,
        ticket: Ticket,
        release: &Release,
        now_ms: u32,
    ) -> Option<Answer> {
        self.expire(now_ms);
        let scope = release.scope;
        let mut all = self.scopes.iter_mut();
        let Some(Scope { lease, next, .. }) = all.find(|s| s.id == scope) else {
            return phone.refuse(ticket, Reason::OutOfRange, 0);
        };
        let answer = phone.answer(ticket, &Released { scope })?;
        let connection = phone.id();
        *next = next.filter(|next| next.connection != connection);
        if lease.is_held_by(connection) {
            *lease = Lease::Ended(End {
                scope,
                connection,
                by: EndedBy::Release,
            });
        }
        Some(answer)
    }

    /// The connection is gone, and all its leases and turns with it.
    pub fn end(&mut self, phone: &Connection) {
        self.end_connection(phone.id());
    }

    /// The same, if only the number of the connection is left.
    pub fn end_connection(&mut self, connection: u32) {
        for Scope { next, .. } in &mut self.scopes {
            *next = next.filter(|next| next.connection != connection);
        }
        self.end_if(EndedBy::Connection, |lease| lease.is_held_by(connection));
    }

    /// The next lease that has ended. Each end comes exactly once. Ask before each message of a phone, and
    /// after [`wait_ms`](Self::wait_ms).
    pub fn next_end(&mut self, now_ms: u32) -> Option<End> {
        self.expire(now_ms);
        self.scopes
            .iter_mut()
            .find_map(|Scope { lease, next, .. }| {
                let Lease::Ended(end) = *lease else {
                    return None;
                };
                *lease = Lease::Free;
                // Until now, the next phone got `Busy`. A slow program must not cost it its turn.
                if let Some(next) = next {
                    let more = next.left(now_ms).unwrap_or(0).saturating_sub(TURN_MS);
                    (next.since_ms, next.wait_ms) = (now_ms, more as u16);
                }
                Some(end)
            })
    }

    /// How long until [`next_end`](Self::next_end) has something to say, if nothing else happens. `None` if
    /// no lease is held.
    pub fn wait_ms(&self, now_ms: u32) -> Option<u32> {
        let all = self.scopes.iter().map(|scope| &scope.lease);
        let taken = all.filter(|lease| !matches!(lease, Lease::Free));
        taken.map(|lease| lease.left(now_ms).unwrap_or(0)).min()
    }
}
