//! What all phones see and steer together: the state of the device, and who may change it.

use core::cell::RefCell;

use auris_protocol::{
    End, EndedBy, Leases, Record, Requests, State, Ticket, Why,
    auris::{Ended, Request},
    limits,
};
use embassy_futures::select::{Either, select};
use embassy_sync::{
    blocking_mutex::{Mutex, raw::CriticalSectionRawMutex},
    signal::Signal,
};
use embassy_time::{Instant, Timer};

use crate::{Asked, Next, Session, sending::Line};

type Wake = Signal<CriticalSectionRawMutex, ()>;

/// The state and the leases of the device, for all its phones. A program that has it calls [`next`](Self::next) and
/// [`receive`](Self::receive) here instead of those of the [`Session`]. Then `Sync`, `Take` and `Release` are answered,
/// each change goes to each phone that has asked with `Sync`, and a phone hears when the time of its lease is up.
///
/// The program does three things:
///
/// - [`set`](Self::set) for each record, before the first phone can connect, and then for each change.
/// - A command of the product, when [`receive`](Self::receive) gives one. If it needs a lease, the phone holds it.
/// - **Making safe what a lease controls**, each time [`lease_ended`](Self::lease_ended) says so.
///
/// ```ignore
/// let start = u32::from_le_bytes(random);     // a new one at each start
/// let leases = Leases::new(messages::LEASES, limits::LEASE_MS);
/// let shared = Shared::new(messages::State::new(start), leases);
/// ```
pub struct Shared<S, const SCOPES: usize> {
    now: Mutex<CriticalSectionRawMutex, RefCell<Now<S, SCOPES>>>,
    /// One for each seat at the desk.
    phones: [Wake; limits::PHONES],
    /// The time at which the next lease ends may be another one.
    leases: Wake,
}

struct Now<S, const SCOPES: usize> {
    state: S,
    leases: Leases<SCOPES>,
    seats: [Seat<SCOPES>; limits::PHONES],
}

struct Seat<const SCOPES: usize> {
    /// The number of the connection, or 0.
    connection: u32,
    /// The leases whose time is up, and the phone does not know that yet.
    ended: [Option<u8>; SCOPES],
}

impl<const SCOPES: usize> Seat<SCOPES> {
    const EMPTY: Self = Self {
        connection: 0,
        ended: [None; SCOPES],
    };

    /// The phone has the lease again, so its end is no news any more.
    fn has_again(&mut self, scope: u8) {
        for ended in &mut self.ended {
            ended.take_if(|ended| *ended == scope);
        }
    }
}

impl<R, const RECORDS: usize, const BYTES: usize, const SCOPES: usize>
    Shared<State<R, RECORDS, BYTES>, SCOPES>
where
    R: auris_protocol::Records,
{
    /// The types with the sizes of the product are `messages::State` and `messages::LEASES`.
    pub const fn new(state: State<R, RECORDS, BYTES>, leases: Leases<SCOPES>) -> Self {
        Self {
            now: Mutex::new(RefCell::new(Now {
                state,
                leases,
                seats: [const { Seat::EMPTY }; limits::PHONES],
            })),
            phones: [const { Signal::new() }; limits::PHONES],
            leases: Signal::new(),
        }
    }

    fn now<T>(&self, look: impl FnOnce(&mut Now<State<R, RECORDS, BYTES>, SCOPES>) -> T) -> T {
        self.now.lock(|now| look(&mut now.borrow_mut()))
    }

    /// Gives a record its value, and wakes the phones, which get it with their next [`next`](Self::next). The same value as
    /// before is not sent. Fails if a field breaks a limit of the schema, and then the old value stays. Any thread may call
    /// this.
    pub fn set<T: Record>(&self, record: &T) -> Result<(), Why> {
        self.now(|now| now.state.set(record))?;
        self.phones.iter().for_each(|phone| phone.signal(()));
        Ok(())
    }

    /// As [`Session::next`]. It also sends the phone what it does not have yet. **Call it until it gives
    /// [`Next::Ended`]:** only then the leases of this phone end with its connection, and its place is free.
    ///
    /// If the program drops the session before that, this phone keeps its place, and a lease lasts until its time is up. Both
    /// end at the latest when another phone gets the same place at the desk.
    ///
    /// It can be given up while it waits, and nothing gets lost.
    pub async fn next<'p>(&self, session: &mut Session<'_, 'p>) -> Next<'p> {
        let Some(at) = session.seat else {
            // It can prove nothing, so there is nothing for it here.
            return session.next().await;
        };
        let connection = session.connection.id();
        self.now(|now| {
            let before = now.seats[at].connection;
            if before == connection {
                return;
            }
            now.seats[at] = Seat {
                connection,
                ..Seat::EMPTY
            };
            // The program has dropped that session before its end.
            if before != 0 {
                now.state.end_connection(before);
                now.leases.end_connection(before);
                self.leases.signal(());
            }
        });
        loop {
            self.send(session, at);
            match select(session.next(), self.phones[at].wait()).await {
                Either::First(Next::Ended(ended)) => {
                    self.now(|now| {
                        now.state.end(&session.connection);
                        now.leases.end(&session.connection);
                        now.seats[at] = Seat::EMPTY;
                    });
                    self.leases.signal(());
                    return Next::Ended(ended);
                }
                Either::First(next) => return next,
                Either::Second(()) => {}
            }
        }
    }

    /// Gives the session one message, if there is one and room for it. If there is no room, `Next::Sent` comes later.
    fn send(&self, session: &mut Session<'_, '_>, at: usize) {
        let written = session.write(|connection, out| {
            self.now(|now| {
                let ended = &mut now.seats[at].ended;
                if let Some(scope) = ended.iter_mut().find_map(Option::take) {
                    return connection.tell(&Ended { scope }, out).map(Some);
                }
                now.state.next(connection, out)
            })
        });
        match written {
            // It is no longer in the list, so the phone would never get it.
            Ok(true) if !session.listens(Line::Reply) => session.connection.end(),
            Ok(_) => {}
            // The phone takes no messages of this size, and the next try would fail too.
            Err(_) => session.connection.end(),
        }
    }

    /// As [`Session::receive`], but it answers `Sync`, `Take` and `Release` too. A command that needs a lease comes only from
    /// the phone that holds it now.
    ///
    /// If the program does the command later, it asks [`allow`](Self::allow) right before that.
    pub fn receive<'s, C: Requests<'s>>(&self, session: &'s mut Session) -> Option<Asked<'s, C>> {
        let id = session.connection.id();
        let seat = session.seat;
        let holds = |scope| self.now(|now| now.leases.holds(id, scope, now_ms()));
        session.receive_and(holds, |phone, ticket, request| {
            // Without a seat it still gets its Welcome and refusals. Its message has to go, or `next` would give it for ever.
            let Some(at) = seat else {
                return Err((ticket, request));
            };
            self.now(|now| {
                let now_ms = now_ms();
                let answer = match request {
                    Request::Sync(known) => now.state.sync(phone, ticket, &known),
                    Request::Take(take) => {
                        let answer = now.leases.take(phone, ticket, &take, now_ms);
                        if now.leases.holds(id, take.scope, now_ms).is_some() {
                            now.seats[at].has_again(take.scope);
                        }
                        self.leases.signal(());
                        answer
                    }
                    Request::Release(release) => {
                        let answer = now.leases.release(phone, ticket, &release, now_ms);
                        self.leases.signal(());
                        answer
                    }
                    other => return Err((ticket, other)),
                };
                Ok(answer)
            })
        })
    }

    /// Whether the command of this ticket may still be done. Ask right before doing a command that has waited, because its
    /// lease may have ended since it came. A new lease of the same phone does not count for it.
    pub fn allow(&self, ticket: &Ticket) -> bool {
        self.now(|now| now.leases.allow(ticket, now_ms()))
    }

    /// Waits until a lease has ended: by its time, because the phone gave it back, or with its connection. **Bring what it
    /// controls into its safe state at once**, and do not switch it on again for a new lease.
    ///
    /// Let one task call this again and again, beside the phones and in the same thread, for example with `join`. Each end
    /// comes once. Until it has come out of here, `Take` gets `Busy`, so nobody steers before the program has heard of the
    /// end. It can be given up while it waits, and nothing gets lost.
    ///
    /// If the time is up, this also tells the phone.
    pub async fn lease_ended(&self) -> End {
        loop {
            let (end, wait) = self.now(|now| {
                let now_ms = now_ms();
                let end = now.leases.next_end(now_ms);
                if let Some(end) = end.filter(|end| end.by == EndedBy::Time) {
                    let seat = now
                        .seats
                        .iter_mut()
                        .position(|s| s.connection == end.connection);
                    if let Some(at) = seat {
                        let seat = &mut now.seats[at];
                        seat.has_again(end.scope);
                        if let Some(free) = seat.ended.iter_mut().find(|ended| ended.is_none()) {
                            *free = Some(end.scope);
                        }
                        self.phones[at].signal(());
                    }
                }
                (end, now.leases.wait_ms(now_ms))
            });
            if let Some(end) = end {
                return end;
            }
            let changed = self.leases.wait();
            match wait {
                Some(ms) => {
                    select(changed, Timer::after_millis(ms.into())).await;
                }
                None => changed.await,
            }
        }
    }
}

/// It wraps, and the leases expect that.
fn now_ms() -> u32 {
    Instant::now().as_millis() as u32
}
