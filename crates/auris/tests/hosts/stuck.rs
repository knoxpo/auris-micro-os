//! A device for three phones, some of which take nothing, ask without end, or go away at any moment. The others
//! must not notice. The device has the real Bluetooth host. The phones are only bytes, so they can be as wrong
//! as they like. Only for this computer.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    future::poll_fn,
    vec::Vec,
};

use auris::{
    bluetooth::{self, Bluetooth, Device, Event, Link, Phone, Reason},
    embassy_futures::{
        join::{join, join3},
        poll_once,
        select::{Either, select, select4},
    },
    embassy_time::{Duration, Instant, Timer},
};
use trouble_host::prelude::{DefaultPacketPool, PacketPool};

use super::hosts::{
    air::{Air, Controller, Side},
    boxed,
};

#[bluetooth::device(name = "Stuck", connections = 3)]
struct Test {
    values: Values,
}

#[bluetooth::service(uuid = "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20")]
struct Values {
    /// The device refuses 255.
    #[value(uuid = "6b2f0001-7f0a-4c39-9d3c-1f6a3d1c5e20", read, write, notify)]
    number: u8,
    #[value(uuid = "6b2f0002-7f0a-4c39-9d3c-1f6a3d1c5e20", write_without_response)]
    sink: u8,
    #[value(uuid = "6b2f0003-7f0a-4c39-9d3c-1f6a3d1c5e20", write)]
    other: u8,
}
// Where these are in the table of the device.
const NUMBER: u8 = 16;
const SINK: u8 = 19;
const OTHER: u8 = 21;

type TestDevice<'d, 'a> = Device<'d, Test, Controller<'a>>;

/// What the program does with a write.
#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    Accepts,
    Refuses,
    /// It only drops the event.
    Drops,
    /// It waits until the first `Pending`, and no longer.
    GivesUpAccept,
    GivesUpRefuse,
    /// It never waits for what `refuse` returns.
    ForgetsRefuse,
}

#[derive(Default)]
struct Shared {
    /// It keeps each write until `goes_on`, sends a number, and then does this.
    keeps: Cell<Option<How>>,
    goes_on: Cell<bool>,
    /// It does nothing at all.
    is_busy: Cell<bool>,
    /// The program gives up whatever it waits for, after a random time.
    gives_up: Cell<bool>,
    /// It always has a number for each phone that wants it.
    tells: Cell<bool>,
    random: Cell<u32>,
    ended: RefCell<Vec<Reason>>,
}

impl Shared {
    fn random(&self, below: u32) -> u32 {
        let next = self.random.get().wrapping_mul(1_103_515_245);
        let next = next.wrapping_add(12_345);
        self.random.set(next);
        (next >> 8) % below
    }

    /// Gives up after a while, if the program does that.
    async fn perhaps<T>(&self, work: impl Future<Output = T>) -> Option<T> {
        let time = match self.gives_up.get() {
            true if self.random(2) == 0 => self.random(300),
            true => self.random(20_000),
            false => 3_600_000_000,
        };
        match select(work, Timer::after_micros(time.into())).await {
            Either::First(done) => Some(done),
            Either::Second(()) => None,
        }
    }
}

/// Serves one phone after the other. Three of it run at once.
async fn serve(device: &TestDevice<'_, '_>, shared: &Shared) {
    loop {
        let phone = device.advertise().await.unwrap();
        let reason = one_phone(device, shared, &phone).await;
        shared.ended.borrow_mut().push(reason);
    }
}

async fn one_phone(device: &TestDevice<'_, '_>, shared: &Shared, phone: &Phone<'_>) -> Reason {
    let values = &device.values;
    let mut told = 0_u8;
    loop {
        while shared.is_busy.get() {
            Timer::after_micros(100).await;
        }
        if shared.tells.get() && phone.has_subscribed(&values.number) {
            let sent = shared.perhaps(phone.notify(&values.number, &told)).await;
            if let Some(Ok(sent)) = sent {
                assert!(sent);
                told = told.wrapping_add(1);
            }
            // The phone gets its turn too.
            Timer::after_micros(50).await;
        }
        let next = shared.perhaps(phone.next());
        let event = match shared.tells.get() {
            true => match select(next, Timer::after_micros(100)).await {
                Either::First(event) => event,
                Either::Second(()) => None,
            },
            false => next.await,
        };
        match event {
            Some(Event::Disconnected(reason)) => return reason,
            Some(Event::Write(write)) if shared.keeps.get().is_some() => {
                while !shared.goes_on.get() {
                    Timer::after_micros(100).await;
                }
                if phone.has_subscribed(&values.number) {
                    phone.notify(&values.number, &7).await.unwrap();
                }
                match shared.keeps.get().unwrap() {
                    How::Accepts => write.accept().await,
                    How::Refuses => write.refuse().await,
                    How::Drops => drop(write),
                    How::GivesUpAccept => drop(poll_once(write.accept())),
                    How::GivesUpRefuse => drop(poll_once(write.refuse())),
                    How::ForgetsRefuse => drop(write.refuse()),
                }
            }
            Some(Event::Write(write)) => {
                if write.get(&values.number) == Some(255) {
                    shared.perhaps(write.refuse()).await;
                } else {
                    shared.perhaps(write.accept()).await;
                }
            }
            _ => {}
        }
    }
}

/// A phone that is nothing but bytes.
#[derive(Clone, Copy)]
pub struct Raw<'a> {
    pub air: &'a Air,
    pub me: usize,
}

pub const VALUES: u8 = 4;
pub const SETTINGS: u8 = 5;
pub const PAIRING: u8 = 6;

impl<'a> Raw<'a> {
    pub fn side(&self) -> &'a Side {
        &self.air.0[self.me]
    }
    fn number(&self) -> u8 {
        0x3F + self.me as u8
    }

    pub async fn send(&self, packet: &[u8]) {
        let radio = Controller {
            air: self.air,
            me: self.me,
        };
        assert_eq!(poll_fn(|cx| radio.poll_send(cx, packet)).await, Ok(()));
    }

    pub async fn connect(&self) {
        let side = self.side();
        side.deaf.set(true);
        side.held.take();
        side.heard.replace(Some(Vec::new()));
        self.send(&[1, 0x0D, 0x20, 0]).await;
        while !side.connected.get() {
            Timer::after_micros(200).await;
        }
    }

    pub async fn say(&self, channel: u8, message: &[u8]) {
        let length = message.len() as u8;
        let head = [2, self.number(), 0, length + 4, 0, length, 0, channel, 0];
        self.send(&[&head, message].concat()).await;
    }

    pub fn holds(&self) {
        self.side().held.replace(Some(Vec::new()));
    }

    /// Takes up to so many of the packets that wait for it, all with one event.
    pub fn takes(&self, most: usize) -> usize {
        let taken: Vec<_> = {
            let mut held = self.side().held.borrow_mut();
            let held = held.as_mut().unwrap();
            let most = most.min(held.len());
            held.drain(..most).collect()
        };
        let count = taken.len();
        if count > 0 {
            let event = [4, 0x13, 5, 1, self.number(), 0, count as u8, 0];
            self.air.0[0].event(&event);
        }
        taken
            .into_iter()
            .for_each(|packet| self.side().take(packet));
        count
    }

    /// The next message about values for this phone, without notifications.
    pub async fn hears(&self, within: Duration) -> Option<Vec<u8>> {
        let end = Instant::now() + within;
        loop {
            {
                let mut heard = self.side().heard.borrow_mut();
                let heard = heard.as_mut().unwrap();
                heard.retain(|packet| packet[7] == VALUES && packet[9] != 0x1B);
                if !heard.is_empty() {
                    return Some(heard.remove(0)[9..].into());
                }
            }
            if Instant::now() >= end {
                return None;
            }
            Timer::after_micros(50).await;
        }
    }

    pub async fn asks(&self, message: &[u8]) -> Vec<u8> {
        self.say(VALUES, message).await;
        let answer = self.hears(AT_ONCE).await;
        answer.unwrap_or_else(|| panic!("phone {} had to wait", self.me))
    }

    /// Both sides have not heard from each other for too long.
    pub fn breaks_off(&self) {
        let side = self.side();
        assert!(side.connected.replace(false));
        side.held.take();
        self.air.0[0].event(&[4, 0x05, 4, 0, self.number(), 0, 0x08]);
    }

    pub async fn is_gone(&self) {
        while self.side().connected.get() {
            Timer::after_millis(1).await;
        }
        self.side().held.take();
    }

    pub async fn leaves(&self) {
        self.send(&[1, 0x06, 0x04, 3, self.number(), 0, 0x13]).await;
    }
}

/// How long a good phone waits for an answer at most.
const AT_ONCE: Duration = Duration::from_millis(5);

/// A good phone: one question after the other, each with the right answer, and then a pause in milliseconds.
async fn is_good(phone: Raw<'_>, pause: u64, done: &Cell<bool>) -> u32 {
    let mut value = 0_u8;
    let mut asked = 0;
    while !done.get() {
        let next = (value + 1) % 200;
        assert_eq!(phone.asks(&[0x12, NUMBER, 0, next]).await, [0x13]);
        value = next;
        let refused = phone.asks(&[0x12, NUMBER, 0, 255]).await;
        assert_eq!(refused, [1, 0x12, NUMBER, 0, 0x13]);
        assert_eq!(phone.asks(&[0x0A, NUMBER, 0]).await, [0x0B, value]);
        // The name of the device.
        assert_eq!(phone.asks(&[0x0A, 3, 0]).await, *b"\x0BStuck");
        asked += 4;
        Timer::after_millis(pause).await;
    }
    asked
}

#[derive(Clone, Copy, Debug)]
enum Attack {
    /// The same question about values.
    Asks(&'static [u8]),
    /// Something that the host answers by itself, on this channel.
    AsksHost(u8, &'static [u8]),
    /// Writes that want no answer. The phone may do that.
    Floods,
    /// Everything together.
    All,
}
use Attack::{All, Asks, AsksHost, Floods};

const ATTACKS: [Attack; 11] = [
    Asks(&[0x0A, 3, 0]),
    Asks(&[0x12, OTHER, 0, 1]),
    // Not allowed, and not a value that is there.
    Asks(&[0x12, 3, 0, 1]),
    Asks(&[0x0A, 99, 0]),
    // Which services are there?
    Asks(&[0x10, 1, 0, 0xFF, 0xFF, 0, 0x28]),
    AsksHost(VALUES, &[2, 23, 0]),
    // No kind of message.
    AsksHost(VALUES, &[0x26, 1, 0]),
    AsksHost(SETTINGS, &[0x0B, 1, 0, 0]),
    // Nobody can pair now.
    AsksHost(PAIRING, &[1, 3, 0, 9, 16, 3, 3]),
    Floods,
    All,
];

impl Attack {
    async fn once(self, phone: Raw<'_>, n: u32) {
        match self {
            Asks(message) => phone.say(VALUES, message).await,
            AsksHost(channel, message) => phone.say(channel, message).await,
            Floods => phone.say(VALUES, &[0x52, SINK, 0, 1]).await,
            All => match ATTACKS[n as usize % (ATTACKS.len() - 1)] {
                Asks(message) => phone.say(VALUES, message).await,
                AsksHost(channel, message) => phone.say(channel, message).await,
                _ => phone.say(VALUES, &[0x52, SINK, 0, 1]).await,
            },
        }
    }
}

struct World<'a> {
    air: &'a Air,
    shared: &'a Shared,
}

impl World<'_> {
    fn phone(&self, me: usize) -> Raw<'_> {
        Raw { air: self.air, me }
    }

    async fn next_end(&self) -> Reason {
        loop {
            if !self.shared.ended.borrow().is_empty() {
                return self.shared.ended.borrow_mut().remove(0);
            }
            Timer::after_millis(1).await;
        }
    }

    /// The memory for packets has no owner again.
    async fn all_is_free(&self) {
        Timer::after_millis(20).await;
        let all: Vec<_> = std::iter::from_fn(DefaultPacketPool::allocate).collect();
        assert_eq!(all.len(), DefaultPacketPool::capacity());
        assert!(self.shared.ended.borrow().is_empty());
    }

    /// One or two phones ask and take nothing, while phone 1 is good.
    async fn attacks(&self) {
        for gives_up in [false, true] {
            self.shared.gives_up.set(gives_up);
            for attack in ATTACKS {
                for attackers in [1, 2] {
                    for few in [false, true] {
                        self.attack(attack, attackers, few).await;
                    }
                }
            }
        }
        self.shared.gives_up.set(false);
    }

    async fn attack(&self, attack: Attack, attackers: usize, few: bool) {
        let good = self.phone(1);
        good.connect().await;
        let done = Cell::new(false);
        let start = Instant::now();
        let bad = async |me| {
            if me > 1 + attackers {
                return;
            }
            let phone = self.phone(me);
            phone.connect().await;
            phone.holds();
            let mut n = 0;
            let flood = matches!(attack, Floods);
            while phone.side().connected.get() && !(flood && n > 100) {
                if !few || n < 2 {
                    attack.once(phone, n).await;
                }
                n += 1;
                let time = if n > 50 { 5_000 } else { 500 };
                Timer::after_micros(time).await;
            }
            if flood {
                // It has done nothing wrong, and only its own writes are lost.
                phone.leaves().await;
            }
            phone.is_gone().await;
        };
        let work = async {
            join(bad(2), bad(3)).await;
            // Whoever asks more and more does not even get the whole time.
            let ms = start.elapsed().as_millis();
            match (attack, few) {
                (Floods, _) => {}
                (_, true) => assert!((4_000..4_020).contains(&ms), "{attack:?}: {ms} ms"),
                (_, false) => assert!(ms < 50, "{attack:?}: {ms} ms"),
            }
            for _ in 0..attackers {
                let expected = match attack {
                    Floods => Reason(0x13),
                    _ => Reason::STUCK,
                };
                assert_eq!(self.next_end().await, expected, "{attack:?}");
            }
            done.set(true);
        };
        let ((), asked) = join(work, is_good(good, 57, &done)).await;
        assert!(asked > 0);
        good.leaves().await;
        assert_eq!(self.next_end().await, Reason(0x13));
        self.all_is_free().await;
    }

    /// The phones do not even confirm the end, so they keep their places. That is all that they can do.
    async fn ignored_ends(&self) {
        let good = self.phone(1);
        good.connect().await;
        let done = Cell::new(false);
        let work = async {
            for me in [2, 3] {
                let phone = self.phone(me);
                phone.connect().await;
                phone.holds();
                phone.side().ignores_end.set(true);
            }
            for n in 0..20_000 {
                All.once(self.phone(2 + n as usize % 2), n / 2).await;
                Timer::after_micros(500).await;
            }
            for me in [2, 3] {
                let phone = self.phone(me);
                assert_eq!(self.next_end().await, Reason::STUCK);
                phone.side().ignores_end.set(false);
                phone.breaks_off();
            }
            done.set(true);
        };
        join(work, is_good(good, 57, &done)).await;
        good.leaves().await;
        assert_eq!(self.next_end().await, Reason(0x13));
        self.all_is_free().await;
    }

    /// A phone that takes one packet in so much time, but takes it, can stay. It misses no answer and no
    /// notification, although the program always has something for it.
    async fn slow_but_good(&self) {
        for gives_up in [false, true] {
            for (every, times) in [(1, 400), (30, 100), (500, 20), (2_000, 10), (3_900, 10)] {
                self.shared.gives_up.set(gives_up);
                self.shared.tells.set(true);
                let phone = self.phone(2);
                phone.connect().await;
                assert_eq!(phone.asks(&[0x12, NUMBER + 1, 0, 1, 0]).await, [0x13]);
                phone.holds();
                let (mut open, mut answers, mut told) = (false, 0, VecDeque::new());
                for _ in 0..times {
                    if !open {
                        phone.say(VALUES, &[0x0A, 3, 0]).await;
                        open = true;
                    }
                    Timer::after_millis(every).await;
                    assert!(phone.side().connected.get(), "{every} ms");
                    phone.takes(1);
                    for packet in phone.side().heard.borrow_mut().as_mut().unwrap().drain(..) {
                        match packet[9] {
                            0x0B => {
                                assert!(std::mem::take(&mut open), "nobody has asked");
                                answers += 1;
                            }
                            0x1B => told.push_back(packet[12]),
                            _ => panic!("{packet:?}"),
                        }
                    }
                }
                assert!(answers >= times / 8, "{answers} of {times}");
                assert!(told.len() as u64 >= times / 4, "{told:?}");
                let in_order = |(a, b): (&u8, &u8)| a.wrapping_add(1) == *b;
                assert!(told.iter().zip(told.iter().skip(1)).all(in_order));
                self.shared.tells.set(false);
                phone.leaves().await;
                assert_eq!(self.next_end().await, Reason(0x13));
                self.shared.gives_up.set(false);
                self.all_is_free().await;
            }
        }
        // This one is too slow.
        let phone = self.phone(2);
        phone.connect().await;
        phone.holds();
        for _ in 0..2 {
            phone.say(VALUES, &[0x0A, 3, 0]).await;
        }
        let start = Instant::now();
        Timer::after_millis(3_999).await;
        assert_eq!(phone.takes(1), 1);
        phone.is_gone().await;
        let ms = start.elapsed().as_millis();
        assert!((7_999..8_005).contains(&ms), "{ms}");
        assert_eq!(self.next_end().await, Reason::STUCK);
        self.all_is_free().await;
    }

    /// The program sends something and then answers a write, so there is no room for the answer yet. In whatever
    /// way it answers, the phone hears the right thing, and can go on.
    async fn no_answer_is_lost(&self) {
        let phone = self.phone(1);
        phone.connect().await;
        assert_eq!(phone.asks(&[0x12, NUMBER + 1, 0, 1, 0]).await, [0x13]);
        self.shared.goes_on.set(true);
        for how in [
            How::Accepts,
            How::Refuses,
            How::Drops,
            How::GivesUpAccept,
            How::GivesUpRefuse,
            How::ForgetsRefuse,
        ] {
            self.shared.keeps.set(Some(how));
            for _ in 0..10 {
                let expected: &[u8] = match how {
                    How::Accepts | How::Drops | How::GivesUpAccept => &[0x13],
                    _ => &[1, 0x12, OTHER, 0, 0x13],
                };
                let answer = phone.asks(&[0x12, OTHER, 0, 1]).await;
                assert_eq!(answer, expected, "{how:?}");
            }
        }
        self.shared.keeps.set(None);
        self.shared.goes_on.set(false);
        phone.leaves().await;
        assert_eq!(self.next_end().await, Reason(0x13));
        self.all_is_free().await;
    }

    /// Something else holds all the memory for packets.
    async fn full_memory(&self) {
        #[derive(Debug, PartialEq)]
        enum Then {
            /// There is some again.
            IsFree,
            BreaksOff,
            /// The program cannot wait for it, so nobody could send the answer later.
            GivesUp,
        }
        for then in [Then::IsFree, Then::BreaksOff, Then::GivesUp] {
            let phone = self.phone(1);
            phone.connect().await;
            let how = match then {
                Then::GivesUp => How::Drops,
                _ => How::Accepts,
            };
            self.shared.keeps.set(Some(how));
            phone.say(VALUES, &[0x12, OTHER, 0, 1]).await;
            Timer::after_millis(1).await;
            let all: Vec<_> = std::iter::from_fn(DefaultPacketPool::allocate).collect();
            self.shared.goes_on.set(true);
            if then != Then::GivesUp {
                assert_eq!(phone.hears(Duration::from_millis(50)).await, None);
                assert!(phone.side().connected.get(), "{then:?}");
            }
            let start = Instant::now();
            let expected = match then {
                Then::IsFree => {
                    drop(all);
                    // It looks again every 10 ms.
                    let answer = phone.hears(Duration::from_millis(15)).await;
                    assert_eq!(answer, Some([0x13].to_vec()));
                    phone.leaves().await;
                    Reason(0x13)
                }
                Then::BreaksOff => {
                    phone.breaks_off();
                    Reason(0x08)
                }
                Then::GivesUp => Reason::STUCK,
            };
            let ended = select(self.next_end(), Timer::after_millis(100)).await;
            assert!(
                matches!(ended, Either::First(reason) if reason == expected),
                "{then:?}"
            );
            assert!(start.elapsed() < Duration::from_millis(30), "{then:?}");
            self.shared.keeps.set(None);
            self.shared.goes_on.set(false);
        }
        self.all_is_free().await;
    }

    /// The program does nothing for a while. Two phones send as much as they can meanwhile, and the question of
    /// the third one still has a place.
    async fn busy_program(&self) {
        let phones = [1, 2, 3].map(|me| self.phone(me));
        for phone in phones {
            phone.connect().await;
        }
        for _ in 0..20 {
            self.shared.is_busy.set(true);
            Timer::after_millis(1).await;
            // The program still waits for an event of each, and takes one more.
            for phone in phones {
                phone.say(VALUES, &[0x52, SINK, 0, 1]).await;
            }
            Timer::after_millis(1).await;
            for _ in 0..20 {
                for phone in &phones[1..] {
                    phone.say(VALUES, &[0x52, SINK, 0, 1]).await;
                    Timer::after_micros(100).await;
                }
            }
            for phone in &phones[1..] {
                phone.say(VALUES, &[0x0A, 3, 0]).await;
                phone.say(VALUES, &[0x0A, 3, 0]).await;
                Timer::after_millis(1).await;
            }
            phones[0].say(VALUES, &[0x0A, 3, 0]).await;
            Timer::after_millis(1).await;
            self.shared.is_busy.set(false);
            for (phone, answers) in phones.iter().zip([1, 2, 2]) {
                for _ in 0..answers {
                    assert_eq!(phone.hears(AT_ONCE).await, Some(b"\x0BStuck".to_vec()));
                }
            }
        }
        for phone in phones {
            phone.leaves().await;
            assert_eq!(self.next_end().await, Reason(0x13));
        }
        self.all_is_free().await;
    }

    /// Each message of a bad phone holds many questions for the host, and a phone comes back again and again to send
    /// them. All answers go through the one queue of the host, and the driver may take one packet at a time.
    async fn many_in_one(&self) {
        let signals = [0x7F, 1, 0, 0].repeat(10);
        let good = self.phone(1);
        // They arrive in every moment around the one in which the program answers the good phone.
        good.connect().await;
        let bad = self.phone(2);
        self.shared.keeps.set(Some(How::Accepts));
        for (time, before) in [0, 30, 100]
            .map(|time| (0..60).map(move |n| (time, 5 * n)))
            .into_iter()
            .flatten()
        {
            bad.connect().await;
            self.air.0[0].takes_time.set(time);
            self.shared.goes_on.set(false);
            good.say(VALUES, &[0x12, OTHER, 0, 1]).await;
            Timer::after_micros(1_000).await;
            join(
                async {
                    Timer::after_micros(before).await;
                    bad.say(SETTINGS, &signals).await;
                },
                async {
                    Timer::after_micros(150).await;
                    self.shared.goes_on.set(true);
                },
            )
            .await;
            let answer = good.hears(AT_ONCE).await;
            assert_eq!(
                answer,
                Some([0x13].to_vec()),
                "{time} us, {before} us before"
            );
            self.air.0[0].takes_time.set(0);
            bad.leaves().await;
            assert_eq!(self.next_end().await, Reason(0x13));
            Timer::after_millis(1).await;
        }
        self.shared.keeps.set(None);
        good.leaves().await;
        assert_eq!(self.next_end().await, Reason(0x13));

        for time in [0, 1, 20, 200, 1_000] {
            self.air.0[0].takes_time.set(time);
            good.connect().await;
            let done = Cell::new(false);
            let visits = async |me| {
                for n in 0..40 {
                    let phone = self.phone(me);
                    phone.connect().await;
                    phone.holds();
                    for _ in 0..4 {
                        phone.say(SETTINGS, &signals).await;
                        Timer::after_micros(self.shared.random(200).into()).await;
                    }
                    if n % 4 == 0 {
                        // The same with single questions, as fast as the controller lets it.
                        for _ in 0..3 {
                            phone.say(SETTINGS, &signals[..4]).await;
                            phone.say(VALUES, &[2, 23, 0]).await;
                        }
                    }
                    Timer::after_micros(self.shared.random(3_000).into()).await;
                    if phone.side().connected.get() {
                        phone.leaves().await;
                    }
                    phone.is_gone().await;
                }
            };
            let work = async {
                join(visits(2), visits(3)).await;
                Timer::after_millis(20).await;
                done.set(true);
            };
            let good_one = async {
                let mut asked = 0;
                while !done.get() {
                    // Each packet of all phones can come first, and each needs its time.
                    let within = AT_ONCE + Duration::from_micros(60 * u64::from(time));
                    good.say(VALUES, &[0x12, OTHER, 0, 1]).await;
                    let answer = good.hears(within).await;
                    assert_eq!(answer, Some([0x13].to_vec()), "{time} us, after {asked}");
                    asked += 1;
                    // A slow driver also needs time for the commands of the host.
                    Timer::after_micros(self.shared.random(500 + 10 * time).into()).await;
                }
                asked
            };
            let ((), asked) = join(work, good_one).await;
            println!("  {time} us for each packet: asked {asked} times");
            for reason in self.shared.ended.borrow_mut().drain(..) {
                // The command that ends a connection can wait for the driver for so long that it meets the next one,
                // which has the same number here. Then the reason is that this side ended it.
                let expected = [Reason(0x13), Reason::STUCK, Reason(0x16)];
                assert!(expected.contains(&reason), "{reason:?}");
            }
            good.leaves().await;
            assert_eq!(self.next_end().await, Reason(0x13));
            self.all_is_free().await;
        }
        self.air.0[0].takes_time.set(0);
    }

    /// The program keeps its thread for longer than a phone may take nothing. The phone has taken its packet
    /// meanwhile, but the host could not read that yet.
    async fn blocked_program(&self) {
        for ms in [3_000, 4_500, 20_000] {
            for others in [0, 1, 8] {
                let phone = self.phone(1);
                let other = self.phone(2);
                phone.connect().await;
                other.connect().await;
                phone.holds();
                phone.say(VALUES, &[0x0A, 3, 0]).await;
                Timer::after_millis(1).await;
                for _ in 0..others {
                    other.say(VALUES, &[0x52, SINK, 0, 1]).await;
                }
                assert_eq!(phone.takes(1), 1);
                super::sim::busy(ms * 1_000);
                Timer::after_millis(5).await;
                assert!(phone.side().connected.get(), "{ms} ms, {others} before");
                assert_eq!(phone.hears(AT_ONCE).await, Some(b"\x0BStuck".to_vec()));
                // It takes nothing now, and that still counts.
                phone.say(VALUES, &[0x0A, 3, 0]).await;
                Timer::after_millis(1).await;
                super::sim::busy(4_500_000);
                Timer::after_millis(5).await;
                assert_eq!(self.next_end().await, Reason::STUCK);
                phone.is_gone().await;
                other.leaves().await;
                assert_eq!(self.next_end().await, Reason(0x13));
                self.all_is_free().await;
            }
        }
    }

    /// Phones come, ask in all ways, take or do not take, and go in all ways, for 2 minutes. Phone 1 is there
    /// all the time.
    async fn long_run(&self) {
        let good = self.phone(1);
        good.connect().await;
        let done = Cell::new(false);
        let start = Instant::now();
        let ends = [const { Cell::new(0_u32) }; 3];
        let random = |below| self.shared.random(below);
        let guest = async |me| {
            let phone = self.phone(me);
            while start.elapsed() < Duration::from_secs(120) {
                self.shared.gives_up.set(random(2) == 0);
                phone.connect().await;
                if random(4) > 0 {
                    phone.holds();
                }
                let attack = ATTACKS[random(ATTACKS.len() as u32) as usize];
                let most = [1, 3, 6, 1_000][random(4) as usize];
                let end = Instant::now() + Duration::from_millis(random(9_000).into());
                let mut n = 0;
                while phone.side().connected.get() && Instant::now() < end {
                    if n < most {
                        attack.once(phone, n).await;
                        n += 1;
                        Timer::after_micros(random(1_000).into()).await;
                    } else {
                        Timer::after_millis(random(1_000).into()).await;
                    }
                    if random(4) == 0 && phone.side().held.borrow().is_some() {
                        phone.takes(random(4) as usize);
                    }
                }
                if phone.side().connected.get() {
                    match random(2) {
                        0 => phone.leaves().await,
                        _ => phone.breaks_off(),
                    }
                }
                phone.is_gone().await;
                Timer::after_millis(random(3_000).into()).await;
            }
        };
        let work = async {
            join(guest(2), guest(3)).await;
            Timer::after_millis(10).await;
            done.set(true);
        };
        let ((), asked, ()) = join3(work, is_good(good, 400, &done), async {
            while !done.get() {
                Timer::after_millis(10).await;
                for reason in self.shared.ended.borrow_mut().drain(..) {
                    let which = match reason {
                        Reason(0x13) => 0,
                        Reason(0x08) => 1,
                        Reason::STUCK => 2,
                        other => panic!("{other:?}"),
                    };
                    ends[which].update(|n| n + 1);
                }
            }
        })
        .await;
        let ends = ends.map(|n| n.get());
        println!("  asked {asked} times. Others left, were lost, were stuck: {ends:?}");
        assert!(ends.iter().all(|n| *n > 5));
        self.shared.gives_up.set(false);
        good.leaves().await;
        assert_eq!(self.next_end().await, Reason(0x13));
        self.all_is_free().await;
    }
}

/// Says what fails, and how long it took on the clock of the simulation.
pub async fn step(name: &str, work: impl Future<Output = ()>) {
    let start = Instant::now();
    let real = std::time::Instant::now();
    println!("{name}");
    work.await;
    println!("  {} ms, {:?}", start.elapsed().as_millis(), real.elapsed());
}

/// Panics if anything is not as it should be.
pub async fn run() {
    let air = Air::default();
    let shared = Shared::default();
    let bluetooth = Bluetooth::new(Controller { air: &air, me: 0 });
    let work = async |device: &TestDevice<'_, '_>| {
        let world = World {
            air: &air,
            shared: &shared,
        };
        let phones = async {
            step("attacks", boxed(|| world.attacks())).await;
            step("ignored_ends", boxed(|| world.ignored_ends())).await;
            step("slow_but_good", boxed(|| world.slow_but_good())).await;
            step("no_answer_is_lost", boxed(|| world.no_answer_is_lost())).await;
            step("full_memory", boxed(|| world.full_memory())).await;
            step("busy_program", boxed(|| world.busy_program())).await;
            step("many_in_one", boxed(|| world.many_in_one())).await;
            step("blocked_program", boxed(|| world.blocked_program())).await;
            step("long_run", boxed(|| world.long_run())).await;
        };
        let serve = || serve(device, &shared);
        select4(serve(), serve(), serve(), phones).await;
    };
    boxed(|| Test::run(bluetooth, work)).await.unwrap();
}
