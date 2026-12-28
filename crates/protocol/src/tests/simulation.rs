//! Gate C-01 without a radio: a device and two phones, with 200 breaks of all kinds.
//!
//! Everything passes as frames, and a break can come between any two of them. The model of the device
//! counts its changes itself, so a mistake in `State` does not hide itself. There is no Bluetooth here, no
//! chip, and no proof: the test gives the phones their role.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use auris_protocol::auris::{
    Ended, Hello, Reason, Release, Request, Role, Sync, Synced, Take, Welcome,
};
use auris_protocol::{
    Connection, Encode, EndedBy, Frames, Header, Joiner, Leases, MAX_FRAME, Message, Reader,
    Received, Record, Ticket, Writer, limits,
};

use super::app::App;
use super::fan::{
    self, Air, Blocked, Command, Current, Faster, FasterReply, Hours, LEASE_MOTOR, LEASES,
    Readings, Rename, RenameReply, SetSpeed, SetSpeedReply, Speed, State, Title,
};
use super::{Random, bytes};

const BREAKS: usize = 200;
const TURN_MS: u32 = limits::TURN_MS;
/// After this time without the other side, a connection is gone.
const SUPERVISION_MS: u32 = 4_000;

impl Random {
    /// True in one of `n` cases.
    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }
}

/// What the device is, counted apart from `State`.
#[derive(Default)]
struct Model {
    start: u32,
    revision: u32,
    /// The last change and the fields of each record.
    records: BTreeMap<u8, (u32, Vec<u8>)>,
}

impl Model {
    fn set<T: Record>(&mut self, record: &T) {
        let mut out = [0; 256];
        let mut to = Writer::new(&mut out);
        Encode::encode(record, &mut to);
        let fields = to.finish().unwrap().to_vec();
        if self.records.get(&T::ID).is_none_or(|old| old.1 != fields) {
            self.revision += 1;
            self.records.insert(T::ID, (self.revision, fields));
        }
    }

    fn fields(&self) -> BTreeMap<u8, Vec<u8>> {
        let all = self.records.iter();
        all.map(|(id, record)| (*id, record.1.clone())).collect()
    }

    /// The records that a phone with this knowledge has to get.
    fn missing(&self, known: &Sync) -> BTreeSet<u8> {
        let same = known.start == self.start;
        let all = self.records.iter();
        let missing = all.filter(|(_, (changed, _))| !same || *changed > known.revision);
        missing.map(|(id, _)| *id).collect()
    }
}

/// The place of one phone in the device.
struct Link {
    connection: Connection,
    joiner: Joiner<512>,
    replies: VecDeque<Vec<u8>>,
    /// The frames of the message that is being sent. The next one has to wait.
    outbox: VecDeque<Vec<u8>>,
    /// What still has to come before Synced.
    sync: Option<BTreeSet<u8>>,
    /// The phone is out of reach, and the device sees it at this time.
    ends_at: Option<u32>,
}

/// A command that waits in the program.
struct Waiting {
    phone: usize,
    ticket: Ticket,
    what: Want,
    /// The lease of the motor when it came, as the program counts them.
    lease: u32,
}

struct Device {
    state: State,
    readings: Readings,
    leases: Leases<2>,
    model: Model,
    links: [Option<Link>; 2],
    queue: VecDeque<Waiting>,
    /// What the program believes: who holds the motor, and whether it turns.
    holder: Option<u32>,
    turns: bool,
    /// How many leases of the motor were given, without renewals.
    given: u32,
    /// The phone that was refused because another one held the motor, and the end of its turn. From what
    /// the phones were told, and not from `Leases`.
    asked: Option<(u32, u32)>,
    /// How often a phone made it faster.
    faster: [u32; 2],
}

impl Device {
    fn new(random: &mut Random) -> Self {
        let start = random.next();
        let mut device = Self {
            state: State::new(start),
            readings: Readings::new(),
            leases: Leases::new(LEASES, 2_000),
            model: Model {
                start,
                ..Model::default()
            },
            links: [None, None],
            queue: VecDeque::new(),
            holder: None,
            turns: false,
            given: 0,
            asked: None,
            faster: [0; 2],
        };
        device.set(&Speed { level: 0 });
        device.set(&Title { title: "fan" });
        device.set(&Blocked);
        // Not always there.
        if random.one_in(2) {
            device.set(&Hours { hours: 1 });
        }
        device
    }

    fn set<T: Record>(&mut self, record: &T) {
        self.state.set(record).unwrap();
        self.model.set(record);
    }

    /// Something happens in the device.
    fn change(&mut self, random: &mut Random) {
        match random.below(4) {
            0 => self.set(&Hours {
                hours: random.next() % 50,
            }),
            1 => self.set(&Air {
                inside: random.next() as i16 % 4,
                outside: random.next() as i16,
            }),
            2 => self.set(&Speed {
                level: random.next() as u8 % 100,
            }),
            // Two at once, so that they wait for each other.
            _ => {
                self.set(&Hours {
                    hours: random.next(),
                });
                self.set(&Speed {
                    level: random.next() as u8 % 100,
                });
            }
        }
    }

    fn end(&mut self, phone: usize) {
        if let Some(link) = self.links[phone].take() {
            self.state.end(&link.connection);
            self.readings.end(&link.connection);
            self.leases.end(&link.connection);
            self.asked = self.asked.filter(|a| a.0 != link.connection.id());
        }
    }

    /// The program looks for ends before anything else.
    fn ends(&mut self, now: u32, seen: &mut Seen) {
        while let Some(end) = self.leases.next_end(now) {
            assert_eq!(end.scope, LEASE_MOTOR);
            assert_eq!(self.holder, Some(end.connection), "an end came twice");
            self.holder = None;
            self.turns = false;
            if let Some((_, until)) = &mut self.asked {
                let left = until.wrapping_sub(now) as i32;
                *until = now.wrapping_add(left.max(TURN_MS as i32) as u32);
            }
            seen.ends[end.by as usize] += 1;
            let mut links = self.links.iter_mut().flatten();
            let link = links.find(|l| l.connection.id() == end.connection);
            // A lease that ended before its connection keeps its own reason.
            assert!(link.is_none() || end.by != EndedBy::Connection);
            if let (Some(link), EndedBy::Time) = (link, end.by) {
                let ended = Ended { scope: end.scope };
                let message = link.connection.tell(&ended, &mut [0; 16]).unwrap().to_vec();
                link.replies.push_back(message);
            }
        }
    }

    fn receive(&mut self, phone: usize, frame: &[u8], now: u32, seen: &mut Seen) {
        self.ends(now, seen);
        let link = self.links[phone].as_mut().unwrap();
        let connection = &mut link.connection;
        let Some(message) = link.joiner.put(frame, now).unwrap() else {
            return;
        };
        let id = connection.id();
        let holds = |scope| self.leases.holds(id, scope, now);
        let answer = match connection.receive::<Command>(message, holds) {
            Received::Answer(answer) => {
                if answer[..2] == [Welcome::GROUP, Welcome::KIND] {
                    // There is no proof yet that could come here.
                    connection.verify_without_proof_in_a_test(Role::User);
                }
                Some(answer)
            }
            Received::Auris(ticket, Request::Sync(known)) => {
                assert!(link.sync.is_none());
                let missing = self.model.missing(&known);
                if known.start == self.model.start {
                    seen.only_changes += 1;
                } else {
                    seen.everything += 1;
                }
                link.sync = Some(missing);
                self.state.sync(connection, ticket, &known)
            }
            Received::Auris(ticket, Request::Take(take)) => {
                let answer = self.leases.take(connection, ticket, &take, now).unwrap();
                // The other phone that waits, if its turn is not over.
                let waits = self.asked.filter(|(other, until)| {
                    let over = self.holder.is_none() && until.wrapping_sub(now) as i32 <= 0;
                    *other != id && !over
                });
                if answer[1] == 129 {
                    assert!([None, Some(id)].contains(&self.holder), "two phones steer");
                    assert_eq!(waits, None, "it was not its turn");
                    if self.holder.is_some() {
                        seen.renewed += 1;
                    } else {
                        assert!(!self.turns, "the output was not off");
                        self.given += 1;
                        seen.turns += u32::from(self.asked.is_some_and(|a| a.0 == id));
                        seen.missed += u32::from(self.asked.is_some_and(|a| a.0 != id));
                    }
                    self.asked = None;
                    self.holder = Some(id);
                } else {
                    assert_eq!(answer[4], Reason::LeaseTaken as u8);
                    let wait = u32::from_le_bytes(answer[5..9].try_into().unwrap());
                    assert!(wait > 0 && wait <= 2_000 + TURN_MS, "{wait}");
                    if self.holder.is_none_or(|holder| holder == id) {
                        assert!(waits.is_some(), "refused, but nobody waits");
                        seen.not_renewed += u32::from(self.holder.is_some());
                        seen.too_early += u32::from(self.holder.is_none());
                    } else {
                        let until = now.wrapping_add(wait + TURN_MS);
                        self.asked.get_or_insert((id, until));
                        seen.taken += 1;
                    }
                }
                Some(answer)
            }
            Received::Auris(ticket, Request::Release(release)) => {
                if self.asked.is_some_and(|a| a.0 == id) {
                    self.asked = None;
                    seen.given_up += 1;
                }
                self.leases.release(connection, ticket, &release, now)
            }
            Received::Auris(_, other) => panic!("{other:?}"),
            Received::Product(ticket, command) => {
                let what = match command {
                    Command::SetSpeed(SetSpeed { level }) => Want::Speed(level),
                    Command::Faster(_) => Want::Faster,
                    Command::Rename(Rename { title }) => Want::Rename(title.into()),
                };
                self.queue.push_back(Waiting {
                    phone,
                    ticket,
                    what,
                    lease: self.given,
                });
                None
            }
            Received::Prove(..) => panic!("nobody proves anything here"),
        };
        link.replies.extend(answer.map(|a| a.to_vec()));
    }

    /// The program does one command, some time after it came.
    fn work(&mut self, now: u32, seen: &mut Seen) {
        let Some(Waiting {
            phone,
            ticket,
            what,
            lease,
        }) = self.queue.pop_front()
        else {
            return;
        };
        let allowed = self.leases.allow(&ticket, now);
        if what.steers() {
            // The program has heard of every end up to now, so both agree.
            let id = self.links[phone].as_ref().map(|l| l.connection.id());
            let holds = id.is_some() && self.holder == id;
            assert!(!allowed || (holds && lease == self.given));
            if holds && lease != self.given {
                seen.of_an_old_lease += 1;
            }
        }
        if !allowed {
            seen.too_late += 1;
        } else {
            match &what {
                Want::Speed(level) => {
                    self.turns = true;
                    self.set(&Speed { level: *level });
                }
                Want::Faster => {
                    self.turns = true;
                    self.faster[phone] += 1;
                }
                Want::Rename(title) => self.set(&Title { title }),
                _ => unreachable!(),
            }
        }
        let Some(link) = &mut self.links[phone] else {
            return;
        };
        let (connection, out) = (&mut link.connection, &mut [0; 512]);
        let reply = if !allowed {
            let answer = connection.refuse(ticket, Reason::NeedsLease, 0);
            answer.map(|a| a.to_vec())
        } else {
            let reply = match what {
                Want::Speed(_) => connection.reply(ticket, &SetSpeedReply, out),
                Want::Faster => connection.reply(ticket, &FasterReply, out),
                _ => connection.reply(ticket, &RenameReply, out),
            };
            // The phone may have a new connection since then.
            reply.ok().map(<[u8]>::to_vec)
        };
        link.replies.extend(reply);
    }

    /// The next message for a phone, once the one before has gone.
    fn next(&mut self, phone: usize, room: usize) {
        let link = self.links[phone].as_mut().unwrap();
        if !link.outbox.is_empty() {
            return;
        }
        let out = &mut [0; 512];
        let message = if let Some(reply) = link.replies.pop_front() {
            reply
        } else if let Some(message) = self.state.next(&mut link.connection, out).unwrap() {
            let (header, fields) = Header::split(message).unwrap();
            if header.group == Synced::GROUP {
                let missing = link.sync.take().unwrap();
                assert!(missing.is_empty(), "Synced came before {missing:?}");
            } else {
                let id = header.kind - 128;
                assert_eq!(fields[4..], self.model.records[&id].1, "an old value");
                if let Some(missing) = &mut link.sync {
                    assert!(missing.remove(&id), "record {id} was not asked for");
                }
            }
            message.to_vec()
        } else if let Some(message) = self.readings.next(&link.connection, out).unwrap() {
            message.to_vec()
        } else {
            return;
        };
        link.outbox = cut(&message, room);
    }
}

fn cut(message: &[u8], room: usize) -> VecDeque<Vec<u8>> {
    let mut frames = Frames::new(message, room).unwrap();
    let mut out = [0; MAX_FRAME];
    std::iter::from_fn(|| frames.next(&mut out).map(<[u8]>::to_vec)).collect()
}

/// What the person at the phone wants.
#[derive(Clone, Debug, PartialEq)]
enum Want {
    Hello,
    Sync,
    Take(u16),
    Release,
    Speed(u8),
    Faster,
    Rename(String),
}

impl Want {
    fn steers(&self) -> bool {
        matches!(self, Self::Speed(_) | Self::Faster)
    }

    /// `repeat` in the schema of the fan. The others here are not wishes of a person.
    fn may_repeat(&self) -> bool {
        matches!(self, Self::Speed(_) | Self::Rename(_))
    }
}

struct Phone {
    app: App,
    connected: bool,
    /// The device is out of reach, and the phone sees it at this time.
    ends_at: Option<u32>,
    joiner: Joiner<512>,
    to_device: VecDeque<Vec<u8>>,
    to_phone: VecDeque<Vec<u8>>,
    room: usize,
    number: u16,
    waiting: BTreeMap<u16, Want>,
    /// Nobody knows whether these happened.
    again: Vec<Want>,
    holds: bool,
    /// Whether the person wants to steer. Otherwise the phone never asks for the lease.
    steers: bool,
    last_count: Option<u16>,
    /// One in so many steps, it takes a frame.
    pace: usize,
    /// How often `Faster` was confirmed, and how often its reply was lost.
    faster: [u32; 2],
}

impl Phone {
    fn new(pace: usize) -> Self {
        Self {
            app: App::default(),
            connected: false,
            ends_at: None,
            joiner: Joiner::new(),
            to_device: VecDeque::new(),
            to_phone: VecDeque::new(),
            room: 20,
            number: 0,
            waiting: BTreeMap::new(),
            again: Vec::new(),
            holds: false,
            steers: true,
            last_count: None,
            pace,
            faster: [0; 2],
        }
    }

    fn ask(&mut self, want: Want) {
        self.number += 1;
        let number = self.number;
        let message = match &want {
            Want::Hello => bytes(
                number,
                &Hello {
                    protocol: [1, 0],
                    schema: fan::VERSION,
                    largest: 512,
                },
            ),
            Want::Sync => bytes(number, &self.app.sync()),
            Want::Take(time) => bytes(
                number,
                &Take {
                    scope: LEASE_MOTOR,
                    time: *time,
                },
            ),
            Want::Release => bytes(number, &Release { scope: LEASE_MOTOR }),
            Want::Speed(level) => bytes(number, &SetSpeed { level: *level }),
            Want::Faster => bytes(number, &Faster { steps: 1 }),
            Want::Rename(title) => bytes(number, &Rename { title }),
        };
        self.to_device.extend(cut(&message, self.room));
        self.waiting.insert(number, want);
    }

    fn lost(&mut self, seen: &mut Seen) {
        self.connected = false;
        self.ends_at = None;
        self.app.lost();
        self.to_device.clear();
        self.to_phone.clear();
        self.holds = false;
        for (_, want) in std::mem::take(&mut self.waiting) {
            if want.may_repeat() {
                self.again.push(want);
            } else if want == Want::Faster {
                self.faster[1] += 1;
                seen.not_known += 1;
            }
        }
    }

    fn receive(&mut self, frame: &[u8], seen: &mut Seen) {
        let Some(message) = self.joiner.put(frame, 0).unwrap() else {
            return;
        };
        let (header, fields) = Header::split(message).unwrap();
        let mut from = Reader::new(fields);
        match (header.group, header.number) {
            (0x41, 0) => return self.app.record(header.kind - 128, fields),
            (0x42, 0) => {
                let count: u16 = from.value().unwrap();
                if let Some(last) = self.last_count.replace(count) {
                    assert_ne!(count, last, "a reading came twice");
                    if count != last.wrapping_add(1) {
                        seen.gaps += 1;
                    }
                }
                seen.readings += 1;
                return;
            }
            (Ended::GROUP, 0) => {
                self.holds = false;
                return;
            }
            _ => {}
        }
        let want = self.waiting.remove(&header.number);
        let want = want.expect("a reply that nobody waits for");
        if header.kind == 255 {
            let reason: u8 = from.value().unwrap();
            assert!([11, 12].contains(&reason), "{want:?} got {reason}");
            return;
        }
        match want {
            Want::Hello => self.ask(Want::Sync),
            Want::Sync => {
                self.app.synced(&from.value().unwrap());
                // Only now the person can see what the device is.
                for want in std::mem::take(&mut self.again) {
                    seen.repeated += 1;
                    self.ask(want);
                }
            }
            Want::Take(_) => self.holds = true,
            Want::Release => self.holds = false,
            Want::Faster => self.faster[0] += 1,
            Want::Speed(_) | Want::Rename(_) => {}
        }
    }

    fn wish(&mut self, random: &mut Random) {
        // Four requests may wait for their reply. After a break, more than one may come again.
        if !self.app.current || self.waiting.len() >= 3 {
            return;
        }
        // Someone who has asked for the lease can lose interest.
        if random.one_in(20) {
            self.steers = !self.steers;
        }
        let want = match random.below(12) {
            0..5 if !self.holds && self.steers => Want::Take(500 + random.below(4_000) as u16),
            // Not needed any more, or a reply was lost.
            5 if !self.holds && random.one_in(3) => Want::Release,
            // It lets go, and at once wants it again. The commands before that still wait.
            0 if self.waiting.len() < 2 => {
                self.ask(Want::Release);
                Want::Take(1_000)
            }
            0 => Want::Release,
            1 if self.steers => Want::Take(1_000),
            2..6 => Want::Speed(random.below(100) as u8),
            6..9 => Want::Faster,
            _ => Want::Rename("x".repeat(random.below(40)) + "y"),
        };
        self.ask(want);
    }
}

/// How often each thing happened, so that a test that never gets there fails.
#[derive(Debug, Default)]
struct Seen {
    only_changes: u32,
    everything: u32,
    /// Breaks in the middle of a sync, and of a message in each direction.
    in_a_sync: u32,
    in_a_message: [u32; 2],
    with_a_lease: u32,
    /// By release, time and connection.
    ends: [u32; 3],
    renewed: u32,
    taken: u32,
    /// The holder wanted to renew while another phone waited.
    not_renewed: u32,
    /// The phone that waited got the lease.
    turns: u32,
    /// It did not come in time, and another one got it.
    missed: u32,
    given_up: u32,
    /// Another phone came during its turn.
    too_early: u32,
    /// Breaks of a phone that waited.
    while_it_waited: u32,
    too_late: u32,
    /// Commands that came under a lease that ended, while their phone holds a new one.
    of_an_old_lease: u32,
    not_known: u32,
    repeated: u32,
    readings: u32,
    gaps: u32,
}

struct World {
    random: Random,
    now: u32,
    ids: u32,
    device: Device,
    phones: [Phone; 2],
    seen: Seen,
    /// The frames of the first phone, both ways.
    frames: usize,
}

impl World {
    fn new(seed: u64, now: u32) -> Self {
        let mut random = Random(seed);
        Self {
            now,
            ids: 0,
            device: Device::new(&mut random),
            phones: [Phone::new(1), Phone::new(4)],
            seen: Seen::default(),
            frames: 0,
            random,
        }
    }

    fn connect(&mut self, at: usize) {
        // The device does not advertise for a phone that it still believes to be there.
        if self.device.links[at].is_some() {
            return;
        }
        self.ids += 1;
        let phone = &mut self.phones[at];
        phone.connected = true;
        phone.joiner = Joiner::new();
        phone.room = [20, 182, 244][self.random.below(3)];
        phone.last_count = None;
        phone.ask(Want::Hello);
        self.device.links[at] = Some(Link {
            connection: Connection::new(self.ids, fan::VERSION, Role::None),
            joiner: Joiner::new(),
            replies: VecDeque::new(),
            outbox: VecDeque::new(),
            sync: None,
            ends_at: None,
        });
    }

    /// `busy` is false while everybody waits until the rest has arrived.
    fn step(&mut self, busy: bool) {
        let (random, seen) = (&mut self.random, &mut self.seen);
        self.now = self.now.wrapping_add(random.next() % 40);
        let now = self.now;
        let device = &mut self.device;

        if busy && random.one_in(3) {
            device.change(random);
        }
        if busy && random.one_in(2) {
            let current = random.next() as u16;
            device.readings.publish(now, &Current { current }).unwrap();
        }
        let due = |at: Option<u32>| at.is_some_and(|at| now.wrapping_sub(at) < u32::MAX / 2);
        for (at, phone) in self.phones.iter_mut().enumerate() {
            if due(phone.ends_at) {
                phone.lost(seen);
            }
            if device.links[at].as_ref().is_some_and(|l| due(l.ends_at)) {
                device.end(at);
            }
        }
        device.ends(now, seen);

        for (at, phone) in self.phones.iter_mut().enumerate() {
            let Some(link) = &device.links[at] else {
                continue;
            };
            let reach = link.ends_at.is_none() && phone.connected;
            if reach && let Some(frame) = phone.to_device.pop_front() {
                device.receive(at, &frame, now, seen);
                self.frames += 1 - at;
            }
            device.next(at, phone.room);
            let link = device.links[at].as_mut().unwrap();
            // The radio holds a few frames. After that, the device has to wait for the phone.
            if phone.to_phone.len() < 3
                && let Some(frame) = link.outbox.pop_front()
                && reach
            {
                phone.to_phone.push_back(frame);
            }
            if phone.connected
                && random.one_in(phone.pace)
                && let Some(frame) = phone.to_phone.pop_front()
            {
                phone.receive(&frame, seen);
                self.frames += 1 - at;
            }
            if busy && phone.connected && random.one_in(6) {
                phone.wish(random);
            }
        }
        if random.one_in(3) {
            device.work(now, seen);
        }

        // What always has to be true once the program has looked.
        let live = device.links.iter().flatten().map(|l| l.connection.id());
        let live: Vec<_> = live.collect();
        assert!(device.holder.is_none_or(|id| live.contains(&id)));
        assert!(!device.turns || device.holder.is_some(), "it turns alone");
        for at in 0..2 {
            if !self.phones[at].connected && self.random.one_in(4) {
                self.connect(at);
            }
        }
    }

    fn break_off(&mut self, kind: usize, at: usize) {
        let phone = &mut self.phones[at];
        if let Some(link) = &self.device.links[at] {
            let seen = &mut self.seen;
            seen.in_a_sync += u32::from(link.sync.is_some());
            // The first frame has gone, and the last one has not.
            let within = |frames: &VecDeque<Vec<u8>>| frames.front().is_some_and(|f| f[0] < 0x80);
            seen.in_a_message[0] += u32::from(within(&phone.to_device));
            seen.in_a_message[1] += u32::from(within(&link.outbox) || within(&phone.to_phone));
            let id = link.connection.id();
            seen.with_a_lease += u32::from(self.device.holder == Some(id));
            seen.while_it_waited += u32::from(self.device.asked.is_some_and(|a| a.0 == id));
        }
        match kind {
            // The phone leaves.
            0 => {
                phone.lost(&mut self.seen);
                self.device.end(at);
            }
            // The device leaves, and the phone still gets what is on its way.
            1 => {
                self.device.end(at);
                while let Some(frame) = phone.to_phone.pop_front() {
                    phone.receive(&frame, &mut self.seen);
                }
                phone.lost(&mut self.seen);
            }
            // The radio is out of reach. One side sees it later than the other.
            2 => {
                let later = Some(self.now.wrapping_add(SUPERVISION_MS));
                if self.random.one_in(2) {
                    phone.lost(&mut self.seen);
                    if let Some(link) = &mut self.device.links[at] {
                        link.ends_at = later;
                    }
                } else {
                    phone.ends_at = later.filter(|_| phone.connected);
                    self.device.end(at);
                }
            }
            // The device starts again.
            _ => {
                let faster = self.device.faster;
                self.device = Device::new(&mut self.random);
                self.device.faster = faster;
                for phone in &mut self.phones {
                    phone.lost(&mut self.seen);
                }
            }
        }
    }

    fn settle(&mut self) {
        for _ in 0..10_000 {
            self.step(false);
            let quiet = self.device.links.iter().zip(&self.phones).all(|(l, p)| {
                let sent = l.as_ref().is_some_and(|l| {
                    l.outbox.is_empty() && l.replies.is_empty() && l.ends_at.is_none()
                });
                let phone = p.app.current && p.waiting.is_empty() && p.ends_at.is_none();
                sent && phone && p.to_phone.is_empty() && p.to_device.is_empty()
            });
            let all = self.device.model.fields();
            if quiet && self.phones.iter().all(|p| p.app.records == all) {
                return;
            }
        }
        let known = self
            .phones
            .each_ref()
            .map(|p| (p.app.known(), p.app.current));
        panic!("a phone never caught up: {known:?}");
    }

    fn compare(&self) {
        let model = &self.device.model;
        for (at, phone) in self.phones.iter().enumerate() {
            assert_eq!(phone.app.records, model.fields(), "phone {at}");
            let (start, revision) = phone.app.known();
            // It may know more than its number says, and then a record comes once more.
            assert!(start == model.start && revision <= model.revision);
            let (done, [confirmed, not_known]) = (self.device.faster[at], phone.faster);
            assert!(
                (confirmed..=confirmed + not_known).contains(&done),
                "a command that may not come twice was done {done} times, \
                 {confirmed} are confirmed and {not_known} are not known"
            );
        }
    }
}

#[test]
fn two_hundred_disconnects() {
    // The clock wraps at the start, twice somewhere in the middle, and never.
    for (seed, now) in [
        (0x4175_7269_7301, u32::MAX - 1_000),
        (0x4175_7269_7302, u32::MAX - 300_000),
        (0x4175_7269_7303, u32::MAX - 100_000),
        (0x4175_7269_7304, 0),
    ] {
        let mut world = World::new(seed, now);
        world.settle();
        for number in 0..BREAKS {
            for _ in 0..world.random.below(200) {
                world.step(true);
            }
            let (kind, at) = (number % 4, number / 4 % 2);
            // A break needs a connection, but it does not have to be ready.
            while !world.phones[at].connected {
                world.step(true);
            }
            for _ in 0..world.random.below(12) {
                world.step(true);
            }
            world.break_off(kind, at);
            for _ in 0..world.random.below(4) {
                world.device.change(&mut world.random);
            }
            // Sometimes the next break comes before all is well again.
            if world.random.one_in(3) {
                for _ in 0..world.random.below(20) {
                    world.step(true);
                }
                world.break_off(world.random.0 as usize % 4, at);
            }
            world.settle();
            world.compare();
        }
        let lasted = world.now.wrapping_sub(now);
        assert!(lasted > 400_000 && lasted < u32::MAX / 2, "{lasted} ms");
        let seen = &world.seen;
        assert!(seen.only_changes > 100 && seen.everything > 50, "{seen:?}");
        assert!(seen.in_a_sync > 10 && seen.with_a_lease > 10, "{seen:?}");
        assert!(seen.in_a_message.iter().all(|n| *n > 0), "{seen:?}");
        assert!(seen.ends.iter().all(|n| *n > 5), "{seen:?}");
        assert!(seen.renewed > 5 && seen.taken > 5, "{seen:?}");
        assert!(seen.not_renewed > 5 && seen.turns > 5, "{seen:?}");
        assert!(seen.missed > 0 && seen.given_up > 5, "{seen:?}");
        assert!(seen.too_early > 5 && seen.while_it_waited > 0, "{seen:?}");
        assert!(seen.too_late > 0 && seen.not_known > 5, "{seen:?}");
        assert!(seen.of_an_old_lease > 0, "{seen:?}");
        assert!(seen.repeated > 5 && seen.readings > 500, "{seen:?}");
        assert!(seen.gaps > 5, "{seen:?}");
    }
}

/// The first phone comes back, asks for a lease, and uses it. Every kind of break comes after each single
/// frame of that, with the smallest frames there are.
#[test]
fn a_break_after_each_frame() {
    let mut most = 0;
    for kind in 0..4 {
        for frames in 0.. {
            let mut world = World::new(0x4175_7269_7305, u32::MAX - 500);
            world.settle();
            world.break_off(0, 0);
            for _ in 0..4 {
                world.device.change(&mut world.random);
            }
            let title = "a title of two frames";
            world.device.set(&Title { title });
            world.frames = 0;
            let mut asked = 0;
            let mut steps = 0;
            while world.frames < frames && steps < 400 {
                world.step(false);
                steps += 1;
                let phone = &mut world.phones[0];
                phone.room = 20;
                if phone.app.current && phone.waiting.is_empty() && asked < 4 {
                    let title = "a new one in two frames".into();
                    let wants = [
                        Want::Take(1_500),
                        Want::Speed(50),
                        Want::Faster,
                        Want::Rename(title),
                    ];
                    phone.ask(wants[asked].clone());
                    asked += 1;
                }
            }
            if world.frames < frames {
                // It has seen the break after the last one.
                most = most.max(frames);
                break;
            }
            world.break_off(kind, 0);
            world.device.change(&mut world.random);
            world.settle();
            world.compare();
            assert!(!world.device.turns, "kind {kind} after {frames} frames");
        }
    }
    assert!(most > 20, "{most}");
}

/// None of them grows. The numbers are also in the proposal.
#[test]
fn sizes_in_memory() {
    struct All;
    impl auris_protocol::Records for All {
        const ALL: &'static [(u8, usize)] = &[(0, 16); 16];
    }
    let state = size_of::<auris_protocol::State<All, 16, 256>>();
    let readings = size_of::<auris_protocol::Readings<{ limits::TELEMETRY - 4 }>>();
    assert_eq!((state, readings, size_of::<Leases<1>>()), (536, 560, 44));
}
