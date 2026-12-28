//! Which phone may steer what, and for how long.

use crate::auris::{Given, Reason, Release, Released, Take};
use crate::connection::{Answer, Connection, Ticket};
use crate::limits::BUSY_MS;

/// The leases of a device. `messages::LEASES` has the scopes of a schema.
///
/// Nobody can take a lease away from the phone that holds it. It ends when that phone releases it, when
/// its time is up, or with the connection. **Bring what it controls into its safe state each time
/// [`next_end`](Self::next_end) names it**, and do not switch it on again for a new lease. Until the
/// program has heard of an end, nobody gets that lease.
///
/// `now_ms` is any clock that wraps at 32 bits.
pub struct Leases<const SCOPES: usize> {
    limit_ms: u16,
    scopes: [(u8, Lease); SCOPES],
}

#[derive(Clone, Copy)]
enum Lease {
    Free,
    Held {
        connection: u32,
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
            } => u32::from(time_ms).checked_sub(now_ms.wrapping_sub(since_ms)),
            _ => None,
        }
        .filter(|left| *left > 0)
    }

    fn is_held_by(&self, id: u32) -> bool {
        matches!(*self, Self::Held { connection, .. } if connection == id)
    }
}

impl<const SCOPES: usize> Leases<SCOPES> {
    /// `limit_ms` is the longest time that a phone gets. `limits::LEASE_MS` is the one of the proposal.
    pub const fn new(scopes: [u8; SCOPES], limit_ms: u16) -> Self {
        let mut all = [(0, Lease::Free); SCOPES];
        let mut at = 0;
        while at < SCOPES {
            all[at].0 = scopes[at];
            at += 1;
        }
        Self {
            limit_ms,
            scopes: all,
        }
    }

    /// Whether this connection holds the lease now, for [`Connection::receive`].
    pub fn holds(&self, connection: u32, scope: u8, now_ms: u32) -> bool {
        let mut all = self.scopes.iter();
        all.any(|(own, lease)| {
            *own == scope && lease.is_held_by(connection) && lease.left(now_ms).is_some()
        })
    }

    /// Whether the command of this ticket may still be done. **Ask right before doing a command that
    /// waited in a queue**, because its lease may have ended since it came.
    pub fn allow(&self, ticket: &Ticket, now_ms: u32) -> bool {
        let (connection, scope) = (ticket.connection, ticket.lease);
        scope.is_none_or(|scope| self.holds(connection, scope, now_ms))
    }

    /// Ends every lease whose time is up.
    fn expire(&mut self, now_ms: u32) {
        self.end_if(EndedBy::Time, |lease| lease.left(now_ms).is_none());
    }

    fn end_if(&mut self, by: EndedBy, ends: impl Fn(&Lease) -> bool) {
        for (scope, lease) in &mut self.scopes {
            if let Lease::Held { connection, .. } = *lease
                && ends(lease)
            {
                *lease = Lease::Ended(End {
                    scope: *scope,
                    connection,
                    by,
                });
            }
        }
    }

    /// Answers `Take`. The same phone renews its lease like this. The time begins anew, and is what the
    /// phone asked for, up to the limit.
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
        let Some((scope, lease)) = all.find(|l| l.0 == take.scope && time_ms > 0) else {
            return phone.refuse(ticket, Reason::OutOfRange, 0);
        };
        match lease {
            Lease::Ended(_) => return phone.refuse(ticket, Reason::Busy, BUSY_MS),
            Lease::Held { .. } if !lease.is_held_by(connection) => {
                let left = lease.left(now_ms).unwrap_or(0);
                return phone.refuse(ticket, Reason::LeaseTaken, left);
            }
            _ => {}
        }
        let (scope, time) = (*scope, time_ms);
        let answer = phone.answer(ticket, &Given { scope, time })?;
        *lease = Lease::Held {
            connection,
            since_ms: now_ms,
            time_ms,
        };
        Some(answer)
    }

    /// Answers `Release`. A phone that does not hold the lease gets the same answer, and changes nothing,
    /// so that it can ask again after a lost reply.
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
        let Some((_, lease)) = all.find(|l| l.0 == scope) else {
            return phone.refuse(ticket, Reason::OutOfRange, 0);
        };
        let answer = phone.answer(ticket, &Released { scope })?;
        let connection = phone.id();
        if lease.is_held_by(connection) {
            *lease = Lease::Ended(End {
                scope,
                connection,
                by: EndedBy::Release,
            });
        }
        Some(answer)
    }

    /// The connection is gone, and all its leases with it.
    pub fn end(&mut self, phone: &Connection) {
        self.end_if(EndedBy::Connection, |lease| lease.is_held_by(phone.id()));
    }

    /// The next lease that has ended. Each end comes exactly once. Ask before each message of a phone, and
    /// after [`wait_ms`](Self::wait_ms).
    pub fn next_end(&mut self, now_ms: u32) -> Option<End> {
        self.expire(now_ms);
        self.scopes.iter_mut().find_map(|(_, lease)| {
            let Lease::Ended(end) = *lease else {
                return None;
            };
            *lease = Lease::Free;
            Some(end)
        })
    }

    /// How long until [`next_end`](Self::next_end) has something to say, if nothing else happens. `None` if
    /// no lease is held.
    pub fn wait_ms(&self, now_ms: u32) -> Option<u32> {
        let all = self.scopes.iter().map(|(_, lease)| lease);
        let taken = all.filter(|lease| !matches!(lease, Lease::Free));
        taken.map(|lease| lease.left(now_ms).unwrap_or(0)).min()
    }
}
