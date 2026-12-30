//! A product with state and leases, written as a program would write it, and beside it what the test needs to know.

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, VecDeque},
    future::pending,
};

use auris::{
    bluetooth::{__private::Services, Device},
    connect::{
        Asked, Connect, Desk, Ended, Next, Shared,
        protocol::{
            EndedBy, Leases, Record, Ticket, Writer,
            auris::{Device as About, Reason, Request, Role},
        },
    },
    embassy_futures::select::{Either3, select3},
    embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal},
    embassy_time::{Instant, Timer},
};

use super::{air::Controller, device::DEVICE_ID, flash::Rng};

/// A schema with several records and two leases.
#[rustfmt::skip]
#[allow(dead_code)]
#[path = "../../../protocol/tests/fan/messages.rs"]
pub mod messages;
use messages::{
    Blocked, Command, Faster, FasterReply, Hours, LEASE_MOTOR, LEASES, Rename, RenameReply,
    SetSpeed, SetSpeedReply, Speed, State, Title,
};

/// The longest lease here.
pub const LEASE_MS: u16 = 2_000;

/// What a phone without a proof may not do, whatever the state is: who the device is, its name, the other phones, the
/// state, the lease, giving it back, and the commands of the product.
pub const FORBIDDEN: [(u8, u8, &[u8]); 9] = [
    (1, 2, &[]),
    (1, 3, &[1, b'x']),
    (1, 4, &[]),
    (2, 1, &[0; 8]),
    (3, 1, &[1, 0xD0, 7]),
    (3, 2, &[1]),
    (0x40, 1, &[50]),
    (0x40, 2, &[1]),
    (0x40, 3, &[1, b'x']),
];

/// A command that was done, or that a phone has sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Does {
    Speed(u8),
    /// Twice is not the same as once.
    Faster(u8),
    Rename(String),
}

impl Does {
    /// It needs the lease of the motor.
    pub fn steers(&self) -> bool {
        !matches!(self, Self::Rename(_))
    }
}

/// What the device has done for the owner, and for the user, since the first start.
#[derive(Default)]
pub struct Done(pub [RefCell<VecDeque<Does>>; 2]);

pub struct Fan {
    now: Shared<State, { LEASES.len() }>,
    /// The state, kept apart from the package that is being tested.
    pub truth: RefCell<BTreeMap<u8, Vec<u8>>>,
    pub motor: Cell<bool>,
    done: &'static Done,
    /// How each lease has ended.
    pub ends: RefCell<Vec<EndedBy>>,
    /// How the connections have ended.
    pub ended: RefCell<Vec<Ended>>,
    /// Commands that wait.
    pub waiting: Cell<usize>,
    /// Commands whose lease was over when their turn came.
    pub too_late: Cell<u32>,
    random: RefCell<Rng>,
    /// The program leaves the loop of one phone, and drops the session before its end.
    pub leaves: Signal<NoopRawMutex, ()>,
}

struct Waiting {
    ticket: Ticket,
    what: Does,
    at: Instant,
    /// It is not done right after it came.
    is_late: bool,
}

impl Fan {
    /// As after a start of the device.
    pub fn new(mut random: Rng, done: &'static Done) -> Self {
        let state = State::new(random.next() as u32);
        let fan = Self {
            now: Shared::new(state, Leases::new(LEASES, LEASE_MS)),
            truth: RefCell::default(),
            motor: Cell::new(false),
            done,
            ends: RefCell::default(),
            ended: RefCell::default(),
            waiting: Cell::new(0),
            too_late: Cell::new(0),
            random: RefCell::new(random),
            leaves: Signal::new(),
        };
        fan.set(&Speed { level: 0 });
        fan.set(&Title { title: "fan" });
        fan.set(&Blocked);
        fan
    }

    pub fn set<T: Record>(&self, record: &T) {
        let mut out = [0; 64];
        let mut to = Writer::new(&mut out);
        record.encode(&mut to);
        let fields = to.finish().unwrap().to_vec();
        self.truth.borrow_mut().insert(T::ID, fields);
        self.now.set(record).unwrap();
    }

    /// Something happens in the device.
    pub fn changes(&self) {
        let random = self.random.borrow_mut().next();
        let hours = random as u32 % 100;
        self.set(&Hours { hours });
        if random >> 40 & 1 == 0 {
            let (inside, outside) = ((random >> 32) as i16, 3);
            self.set(&messages::Air { inside, outside });
        }
    }

    pub async fn stops_without_a_lease(&self) -> ! {
        loop {
            let end = self.now.lease_ended().await;
            assert_eq!(end.scope, LEASE_MOTOR);
            self.motor.set(false);
            self.set(&Speed { level: 0 });
            self.ends.borrow_mut().push(end.by);
        }
    }

    pub async fn serve<S: Services>(
        &self,
        device: &Device<'_, S, Controller<'static>>,
        connect: &Connect,
        desk: &'static Desk,
    ) -> ! {
        loop {
            let phone = device.advertise().await.unwrap();
            let mut session = connect.session(phone, messages::VERSION, desk);
            // This program does some of the commands a little later.
            let mut waiting = VecDeque::<Waiting>::new();
            let mut rounds = (Instant::now(), 0);
            let ended = loop {
                if rounds.0 != Instant::now() {
                    rounds = (Instant::now(), 0);
                }
                rounds.1 += 1;
                assert!(rounds.1 < 1_000, "the program goes round without waiting");
                if session.has_room() && waiting.front().is_some_and(|w| w.at <= Instant::now()) {
                    let next = waiting.pop_front().unwrap();
                    let Waiting { ticket, what, .. } = next;
                    self.waiting.update(|n| n - 1);
                    if next.is_late && !self.now.allow(&ticket) {
                        self.too_late.update(|n| n + 1);
                        let no = session.connection().refuse(ticket, Reason::NeedsLease, 0);
                        assert!(session.answer(&no.unwrap()));
                        continue;
                    }
                    self.does(session.connection().role(), what.clone());
                    let written = session.write(|phone, out| {
                        match what {
                            Does::Speed(_) => phone.reply(ticket, &SetSpeedReply, out),
                            Does::Faster(_) => phone.reply(ticket, &FasterReply, out),
                            Does::Rename(_) => phone.reply(ticket, &RenameReply, out),
                        }
                        .map(Some)
                    });
                    assert!(written.unwrap());
                }
                let due = async {
                    match waiting.front() {
                        // If there is no room, `Next::Sent` comes.
                        Some(next) if next.at > Instant::now() => Timer::at(next.at).await,
                        _ => pending().await,
                    }
                };
                match select3(self.now.next(&mut session), due, self.leaves.wait()).await {
                    Either3::First(Next::Message) => {}
                    Either3::First(Next::Ended(ended)) => break Some(ended),
                    Either3::First(Next::Sent | Next::Write(_)) | Either3::Second(()) => continue,
                    Either3::Third(()) => break None,
                }
                let (ticket, what) = match self.now.receive::<Command>(&mut session) {
                    None => continue,
                    Some(Asked::Auris(ticket, Request::GetDevice(_))) => {
                        let about = About {
                            id: DEVICE_ID,
                            product: "fan",
                            name: &desk.name(),
                            firmware: [0, 1, 0],
                        };
                        let written =
                            session.write(|phone, out| phone.reply(ticket, &about, out).map(Some));
                        assert!(written.unwrap(), "no room for an answer");
                        continue;
                    }
                    Some(Asked::Auris(_, other)) => panic!("{other:?}"),
                    Some(Asked::Product(ticket, command)) => {
                        let what = match command {
                            Command::SetSpeed(SetSpeed { level }) => Does::Speed(level),
                            Command::Faster(Faster { steps }) => Does::Faster(steps),
                            Command::Rename(Rename { title }) => Does::Rename(title.into()),
                        };
                        (ticket, what)
                    }
                };
                let ms = self.random.borrow_mut().below(3) as u64 * 15;
                self.waiting.update(|n| n + 1);
                waiting.push_back(Waiting {
                    ticket,
                    what,
                    is_late: ms > 0 || !waiting.is_empty(),
                    at: Instant::now() + auris::embassy_time::Duration::from_millis(ms),
                });
            };
            let Some(ended) = ended else {
                self.waiting.update(|n| n - waiting.len());
                continue;
            };
            assert_eq!(session.connection().role(), Role::None);
            for Waiting { ticket, what, .. } in waiting {
                self.waiting.update(|n| n - 1);
                assert!(!what.steers() || !self.now.allow(&ticket));
            }
            self.ended.borrow_mut().push(ended);
        }
    }

    fn does(&self, role: Role, what: Does) {
        match &what {
            Does::Speed(level) => {
                self.motor.set(true);
                self.set(&Speed { level: *level });
            }
            Does::Faster(_) => self.motor.set(true),
            Does::Rename(title) => self.set(&Title { title }),
        }
        let at = match role {
            Role::Owner => 0,
            Role::User => 1,
            Role::None => panic!("a phone without a proof gives a command"),
        };
        self.done.0[at].borrow_mut().push_back(what);
    }
}
