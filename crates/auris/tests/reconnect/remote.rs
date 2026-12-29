//! A phone whose app shows the state and steers. It lives longer than its connections and than each start of the device.

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, VecDeque},
};

use auris::{
    connect::protocol::{
        Header, Message, Reader,
        auris::{Ended, Given, Reason, Release, Released, Role, Synced, Take},
    },
    embassy_futures::select::{Either, select},
    embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal},
    embassy_time::{Duration, Instant, Timer},
};

use super::{
    app::App as Synchronised,
    device::World,
    fan::{Does, Done, LEASE_MS, messages::LEASE_MOTOR},
    flash::Rng,
    phone::{App, No, User},
};

/// How far a connection has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Away,
    Encryption,
    Hello,
    /// The proof with its key.
    Proof,
    /// The proof with the label code.
    Label,
    Sync,
    Ready,
}

/// How a connection breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// The phone ends it.
    Leaves,
    /// The phone hears and says nothing any more. The device notices that after so many milliseconds.
    OutOfReach(u64),
    /// Somebody sends an old command of this phone once more: one of its last connection, or the last one of this.
    Replays { of_this_one: bool },
}

/// What the app asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Want {
    Sync,
    Take(u16),
    Release,
    Command(Does),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Heard {
    Nothing,
    Done,
    Refused,
}

/// How often something happened, so that a test that never gets there fails.
#[derive(Clone, Copy, Debug, Default)]
pub struct Counts {
    pub connections: u32,
    pub given: u32,
    pub renewed: u32,
    pub taken: u32,
    /// It wanted to renew, but the other one had asked.
    pub not_renewed: u32,
    pub done: u32,
    pub refused: u32,
    pub not_known: u32,
    pub new_bluetooth_keys: u32,
    pub label_codes: u32,
    pub turned_away: u32,
}

pub struct Remote {
    pub user: User,
    pub role: Role,
    side: usize,
    pub synced: RefCell<Synchronised>,
    /// The person wants to be connected.
    pub on: Cell<bool>,
    pub stage: Cell<Stage>,
    since: Cell<Instant>,
    /// How long each stage took the last time, in microseconds.
    pub lasts: RefCell<BTreeMap<Stage, u64>>,
    pub cut: Cell<Option<Cut>>,
    cuts: Signal<NoopRawMutex, ()>,
    /// Its system lets the app do nothing. The connection stays.
    pub background: Cell<bool>,
    /// The person does all kinds of things.
    pub busy: Cell<bool>,
    /// The app was installed again, and has to show the label code.
    pub label: Cell<bool>,
    pub wants: RefCell<VecDeque<Want>>,
    waiting: RefCell<BTreeMap<u16, (Want, Instant, bool)>>,
    /// Every command that the app has sent and not compared yet, and what it heard.
    sent: RefCell<VecDeque<(Does, Heard)>>,
    /// The app believes that it holds the lease.
    pub holds: Cell<bool>,
    /// The lease lasts at least until then, and at most until then.
    surely: Cell<Option<Instant>>,
    at_most: Cell<Option<Instant>>,
    /// It has asked while the other one held the lease: since when, and how long that counts.
    pub asks: Cell<Option<(Instant, Instant)>>,
    /// An old command, as it went over the air.
    old: RefCell<Option<Vec<u8>>>,
    last: RefCell<Option<Vec<u8>>>,
    pub counts: Cell<Counts>,
    random: RefCell<Rng>,
    number: Cell<u32>,
}

impl Remote {
    pub fn new(user: User, role: Role, side: usize, random: Rng) -> Self {
        Self {
            user,
            role,
            side,
            synced: RefCell::default(),
            on: Cell::new(false),
            stage: Cell::new(Stage::Away),
            since: Cell::new(Instant::MIN),
            lasts: RefCell::default(),
            cut: Cell::new(None),
            cuts: Signal::new(),
            background: Cell::new(false),
            busy: Cell::new(false),
            label: Cell::new(false),
            wants: RefCell::default(),
            waiting: RefCell::default(),
            sent: RefCell::default(),
            holds: Cell::new(false),
            surely: Cell::new(None),
            at_most: Cell::new(None),
            asks: Cell::new(None),
            old: RefCell::new(None),
            last: RefCell::new(None),
            counts: Cell::default(),
            random: RefCell::new(random),
            number: Cell::new(0),
        }
    }

    /// In this moment, or for a replay as soon as the app can.
    pub fn breaks(&self, cut: Cut) {
        self.cut.set(Some(cut));
        self.cuts.signal(());
    }

    fn count(&self, change: impl FnOnce(&mut Counts)) {
        let mut counts = self.counts.get();
        change(&mut counts);
        self.counts.set(counts);
    }

    fn reaches(&self, stage: Stage) {
        let before = self.stage.replace(stage);
        let took = Instant::now().saturating_duration_since(self.since.replace(Instant::now()));
        if stage > before {
            self.lasts.borrow_mut().insert(before, took.as_micros());
        }
    }

    pub fn is_quiet(&self) -> bool {
        let nothing_waits = self.waiting.borrow().is_empty() && self.wants.borrow().is_empty();
        self.stage.get() == Stage::Ready && self.synced.borrow().current && nothing_waits
    }

    /// The output may be on because of this phone.
    pub fn may_steer(&self) -> bool {
        // The clocks of both sides count whole milliseconds.
        let late = Duration::from_millis(3);
        self.at_most
            .get()
            .is_some_and(|end| Instant::now() <= end + late)
    }

    pub fn has_an_old_command(&self) -> bool {
        self.last.borrow().is_some() || self.old.borrow().is_some()
    }

    /// The app has heard of the end of its lease, if there was one.
    pub fn knows_its_lease(&self) -> bool {
        let late = Duration::from_millis(20);
        let is_over = self
            .at_most
            .get()
            .is_none_or(|end| Instant::now() > end + late);
        !(self.holds.get() && is_over)
    }

    /// The connection is gone, for the app. The device may still believe in it, for so long.
    fn lost(&self, device_goes_on: Duration) {
        self.stage.set(Stage::Away);
        self.synced.borrow_mut().lost();
        self.wants.borrow_mut().clear();
        self.waiting.borrow_mut().clear();
        self.holds.set(false);
        self.surely.set(None);
        self.asks.set(None);
        let end = Instant::now() + device_goes_on + Duration::from_millis(20);
        self.at_most.update(|at| at.map(|at| at.min(end)));
        if let Some(last) = self.last.take() {
            self.old.replace(Some(last));
        }
    }

    /// The device starts again, so nothing is left of any connection.
    pub fn restarts(&self) {
        self.lost(Duration::MIN);
        self.at_most.set(None);
        self.cut.set(None);
        self.cuts.reset();
        self.on.set(false);
        self.busy.set(false);
        self.background.set(false);
        self.since.set(Instant::MIN);
    }

    /// Compares what the device has done for this phone with what the app has sent and heard: everything that was confirmed
    /// was done once, nothing that was refused, and all in the order in which it was sent.
    pub fn compare(&self, done: &Done) {
        let mut done = done.0[usize::from(self.role == Role::User)].borrow_mut();
        for (what, heard) in self.sent.take() {
            let is_next = done.front() == Some(&what);
            match heard {
                Heard::Done => {
                    assert!(is_next, "{what:?} was confirmed, and done was {done:?}");
                    done.pop_front();
                    self.count(|n| n.done += 1);
                }
                Heard::Refused => self.count(|n| n.refused += 1),
                Heard::Nothing => {
                    self.count(|n| n.not_known += 1);
                    if is_next {
                        done.pop_front();
                    }
                }
            }
        }
        assert!(done.is_empty(), "done again, or never asked for: {done:?}");
    }

    /// Connects again and again while the person wants that.
    pub async fn life(&self, world: &World<'_, '_>, other: &Remote) -> ! {
        loop {
            if !self.on.get() {
                Timer::after_millis(1).await;
                continue;
            }
            let bluetooth_is_new = self.user.person.key.borrow().is_none();
            if bluetooth_is_new || self.label.get() {
                world.button().await;
            }
            self.count(|n| {
                n.connections += 1;
                n.new_bluetooth_keys += u32::from(bluetooth_is_new);
            });
            let connected = async |link: &super::person::PhoneConnection<'_>| {
                self.reaches(Stage::Encryption);
                let app = App::new(world, self.side, &self.user);
                let talk = async {
                    Timer::after_millis(5).await;
                    app.is_secure.set(self.user.person.secure(link).await);
                    self.talks(&app, other).await
                };
                let cut = async {
                    loop {
                        self.cuts.wait().await;
                        if let Some(cut @ (Cut::Leaves | Cut::OutOfReach(_))) = self.cut.get() {
                            return cut;
                        }
                    }
                };
                match select(cut, Box::pin(talk)).await {
                    Either::Second(done) => {
                        let stage = self.stage.get();
                        self.lost(Duration::MIN);
                        // The device has ended it, because of an old command.
                        self.cut.set(None);
                        (done, stage, app.is_secure.get())
                    }
                    Either::First(cut) => {
                        self.cut.set(None);
                        let ms = if let Cut::OutOfReach(ms) = cut { ms } else { 0 };
                        self.lost(Duration::from_millis(ms));
                        Timer::after_millis(ms).await;
                        (Ok(()), Stage::Away, true)
                    }
                }
            };
            let person = &self.user.person;
            let (done, stage, was_secure) = person.meet(world.air, self.side, connected).await;
            match done {
                Ok(()) => {}
                // The phone has keys that the device does not know, because the connection broke before the proof. The person
                // removes the device in the Bluetooth settings, and presses the button.
                Err(No::Silent) if !was_secure => self.user.forget_bluetooth(),
                // Another phone pairs just now, so the device disconnects this one, and it tries again.
                Err(No::Silent) if stage <= Stage::Hello => self.count(|n| n.turned_away += 1),
                Err(no) => panic!("{:?} in {stage:?}: {no:?}", self.role),
            }
        }
    }

    async fn talks(&self, app: &App<'_>, other: &Remote) -> Result<(), No> {
        self.reaches(Stage::Hello);
        app.start().await?;
        let role = if self.label.get() {
            self.reaches(Stage::Label);
            self.count(|n| n.label_codes += 1);
            let role = app.label_code().await?;
            self.label.set(false);
            role
        } else {
            self.reaches(Stage::Proof);
            app.phone_key().await?
        };
        assert_eq!(role, self.role);
        self.reaches(Stage::Sync);
        self.wants.borrow_mut().push_front(Want::Sync);
        loop {
            if self.background.get() {
                Timer::after_millis(2).await;
                continue;
            }
            if let Some(Cut::Replays { of_this_one }) = self.cut.get()
                && app.may_throw()
                && self.waiting.borrow().is_empty()
            {
                let (last, old) = (self.last.borrow().clone(), self.old.borrow().clone());
                let old = if of_this_one {
                    last.or(old)
                } else {
                    old.or(last)
                };
                let old = old.expect("there is an old command");
                app.say(&[&[0x12, 16, 0], &old[..]].concat())?;
                let start = Instant::now();
                // Records can still be on their way, and nothing else.
                while app.is_connected() {
                    assert!(
                        start.elapsed().as_millis() < 1_000,
                        "the old command was taken"
                    );
                    Timer::after_millis(1).await;
                }
                return Ok(());
            }
            let waits = self.waiting.borrow().len();
            if !self.on.get() && waits == 0 {
                return Ok(());
            }
            if app.may_throw() && self.on.get() {
                let next = self.wants.borrow_mut().pop_front();
                let next = next.or_else(|| self.wishes(waits));
                if let Some(want) = next {
                    self.asks_for(app, want)?;
                }
            }
            match select(app.message(), Timer::after_millis(2)).await {
                Either::First(message) => self.hears(&message?, other),
                Either::Second(()) if app.is_connected() => {}
                Either::Second(()) => return Err(No::Silent),
            }
        }
    }

    /// Another one each time, as far as its field allows.
    pub fn command(&self, kind: usize) -> Want {
        self.number.update(|n| n + 1);
        let n = self.number.get();
        Want::Command(match kind {
            0 => Does::Speed(1 + (n % 100) as u8),
            1 => Does::Faster((n % 11) as u8),
            // Two frames, if they are small.
            _ => Does::Rename(format!("{:?} {n} with a longer text", self.role)),
        })
    }

    fn wishes(&self, waits: usize) -> Option<Want> {
        if !self.busy.get() || self.stage.get() != Stage::Ready || waits >= 3 {
            return None;
        }
        let (roll, time) = {
            let mut random = self.random.borrow_mut();
            (random.below(60), 300 + random.below(2_000) as u16)
        };
        match roll {
            0 | 1 => Some(Want::Take(time)),
            2 => Some(Want::Release),
            3 | 4 => Some(self.command(0)),
            5 | 6 => Some(self.command(1)),
            7 => Some(self.command(2)),
            _ => None,
        }
    }

    fn asks_for(&self, app: &App<'_>, want: Want) -> Result<(), No> {
        let now = Instant::now();
        let held = self.surely.get().is_some_and(|until| until > now);
        let old_end = self.at_most.get();
        let (group, kind, fields) = match &want {
            Want::Sync => {
                let known = self.synced.borrow_mut().sync();
                let fields = [known.start.to_le_bytes(), known.revision.to_le_bytes()].concat();
                (2, 1, fields)
            }
            Want::Take(time) => {
                let until = now + Duration::from_millis(u64::from(*time.min(&LEASE_MS)) + 300);
                self.at_most
                    .set(Some(old_end.map_or(until, |old| old.max(until))));
                let fields = [&[LEASE_MOTOR][..], &time.to_le_bytes()].concat();
                (Take::GROUP, Take::KIND, fields)
            }
            Want::Release => {
                self.surely.set(None);
                self.asks.set(None);
                (Release::GROUP, Release::KIND, vec![LEASE_MOTOR])
            }
            Want::Command(what) => {
                self.sent
                    .borrow_mut()
                    .push_back((what.clone(), Heard::Nothing));
                match what {
                    Does::Speed(level) => (0x40, 1, vec![*level]),
                    Does::Faster(steps) => (0x40, 2, vec![*steps]),
                    Does::Rename(t) => (0x40, 3, [&[t.len() as u8], t.as_bytes()].concat()),
                }
            }
        };
        let number = app.throw(group, kind, &fields)?;
        if matches!(&want, Want::Command(what) if what.steers()) {
            self.last.replace(Some(app.last_thrown.borrow().clone()));
        }
        self.waiting.borrow_mut().insert(number, (want, now, held));
        Ok(())
    }

    fn hears(&self, message: &[u8], other: &Remote) {
        let (header, fields) = Header::split(message).unwrap();
        let mut from = Reader::new(fields);
        match (header.group, header.number) {
            (0x41, 0) => {
                self.synced.borrow_mut().record(header.kind - 128, fields);
                return;
            }
            (Ended::GROUP, 0) => {
                assert_eq!((header.kind, fields), (Ended::KIND, &[LEASE_MOTOR][..]));
                let now = Instant::now();
                let has = self.surely.get().is_some_and(|end| end > now);
                assert!(!has, "the end of an older lease, and the app has a new one");
                self.holds.set(false);
                return;
            }
            _ => {}
        }
        let waiting = self.waiting.borrow_mut().remove(&header.number);
        let (want, asked_at, held) = waiting.expect("a reply that nobody waits for");
        assert!([2, 3, 0x40].contains(&header.group));
        let refused = (header.kind == 255).then(|| {
            let reason: u8 = from.value().unwrap();
            let wait: u32 = from.value().unwrap();
            (reason, Duration::from_millis(wait.into()))
        });
        let now = Instant::now();
        match (want, refused) {
            (Want::Sync, None) => {
                assert_eq!(header.kind, Synced::KIND);
                let synced: Synced = from.value().unwrap();
                self.synced.borrow_mut().synced(&synced);
                self.reaches(Stage::Ready);
            }
            (Want::Take(_), None) => {
                assert_eq!(header.kind, Given::KIND);
                let Given { time, .. } = from.value().unwrap();
                let time = Duration::from_millis(time.into());
                assert!(
                    !other.surely.get().is_some_and(|end| end > now),
                    "two phones steer"
                );
                let asks = other
                    .asks
                    .get()
                    .filter(|(since, until)| *since < asked_at && now < *until);
                assert!(
                    !held || asks.is_none(),
                    "renewed, although the other one had asked"
                );
                self.count(|n| {
                    n.given += u32::from(!held);
                    n.renewed += u32::from(held);
                });
                self.holds.set(true);
                // It began after the app had asked, and before it heard of it. The device counts whole milliseconds.
                let surely = asked_at + time - Duration::from_millis(1);
                self.surely.set(Some(surely));
                self.at_most.set(Some(now + time));
                self.asks.set(None);
            }
            (Want::Take(_), Some((reason, wait))) => {
                if reason == Reason::LeaseTaken as u8 {
                    self.count(|n| {
                        n.taken += u32::from(!held);
                        n.not_renewed += u32::from(held);
                    });
                    // Only the first time counts, and only while the other one holds it. A `Release` that follows gives the
                    // turn up again.
                    let holds = |end: Instant| end > now;
                    let gives_up = |(want, ..): &(Want, Instant, bool)| *want == Want::Release;
                    let stays = !held && !self.waiting.borrow().values().any(gives_up);
                    if stays && other.surely.get().is_some_and(holds) && self.asks.get().is_none() {
                        self.asks.set(Some((now, now + wait)));
                    }
                } else {
                    assert_eq!(reason, Reason::Busy as u8);
                }
            }
            (Want::Release, None) => {
                assert_eq!(header.kind, Released::KIND);
                self.holds.set(false);
                // `Take` may already be on its way again.
                let takes = |(want, ..): &(Want, Instant, bool)| matches!(want, Want::Take(_));
                if !self.waiting.borrow().values().any(takes) {
                    let end = now + Duration::from_millis(5);
                    self.at_most.update(|at| at.map(|at| at.min(end)));
                }
            }
            (Want::Command(what), answer) => {
                let mut sent = self.sent.borrow_mut();
                let mut open = sent
                    .iter_mut()
                    .filter(|(sent, heard)| *sent == what && *heard == Heard::Nothing);
                // An older one that looks the same may be lost, and this is the answer to the last.
                let (_, heard) = open.next_back().expect("it was sent");
                *heard = match answer {
                    None => Heard::Done,
                    Some((reason, _)) => {
                        assert_eq!(reason, Reason::NeedsLease as u8);
                        assert!(what.steers());
                        Heard::Refused
                    }
                };
            }
            (want, Some(refused)) => panic!("{want:?}: {refused:?}"),
        }
    }
}
