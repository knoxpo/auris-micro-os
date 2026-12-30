//! The app on a phone, over the simulated radio. Its messages and proofs are in `tools/phone`.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    ops::Deref,
};

use auris::{
    connect::protocol::auris::{Reason, Role},
    embassy_time::{Instant, Timer},
};
pub use auris_phone::No;
use auris_phone::{
    Link, Talk, Value,
    known::{Kept, ProofKeys},
    label::Knows,
};

use super::{
    air::{Air, VALUES},
    device::{World, messages},
    fan, label,
    person::Person,
};

/// The numbers of the values. They are the same on each connection.
const REQUEST: u8 = 16;
pub const REPLY: u8 = 18;
pub const TELEMETRY: u8 = 21;

pub const fn no(reason: Reason) -> Result<Role, No> {
    Err(No::Refused(reason as u8, 0))
}

/// How a phone got in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Key,
    /// With the label code, after so many keys that the device does not know.
    Label(usize),
    /// With a key all the same, in the round after the label.
    KeyAfterLabel,
}

/// Makes somebody who sits between the phone and the device, for each new connection.
pub type Between = Box<dyn Fn() -> Change>;

/// A person with a phone, and what the app has kept. The app deletes none of its keys by itself, because anybody between
/// the two can say that a key is wrong.
pub struct User {
    pub person: Person,
    number: Cell<u8>,
    /// The device has shown last that it knows this one.
    pub kept: RefCell<Option<Kept>>,
    /// Stored before the last message with the label code. The app never heard whether the device has them too. The newest
    /// is the last one.
    pub maybe: RefCell<Vec<Kept>>,
    /// Those that were in `kept` before.
    pub older: RefCell<Vec<Kept>>,
    /// The phone IDs that the app has tried, in this order.
    pub tried: RefCell<Vec<[u8; 16]>>,
    pub between: RefCell<Option<Between>>,
}

impl User {
    pub fn new(number: u8) -> Self {
        Self {
            person: Person::hidden(number),
            number: Cell::new(number),
            kept: RefCell::default(),
            maybe: RefCell::default(),
            older: RefCell::default(),
            tried: RefCell::default(),
            between: RefCell::default(),
        }
    }

    /// The app is installed again, or somebody deleted what it kept.
    pub fn forget_app(&self) {
        self.kept.take();
        self.maybe.take();
        self.older.take();
    }

    /// The device has shown that it has this key.
    fn is_sure(&self, sure: &Kept) {
        self.maybe.borrow_mut().retain(|kept| kept.id != sure.id);
        self.older.borrow_mut().retain(|kept| kept.id != sure.id);
        let before = self.kept.replace(Some(sure.clone()));
        let before = before.filter(|before| before.id != sure.id);
        self.older.borrow_mut().extend(before);
    }

    /// All keys, in the order in which the app tries them. The device takes one in each connection.
    fn keys(&self) -> Vec<Kept> {
        let mut keys: Vec<_> = self.kept.borrow().iter().cloned().collect();
        for more in [&self.maybe, &self.older] {
            keys.extend(more.borrow().iter().rev().cloned());
        }
        keys
    }

    /// Somebody removed the device in the Bluetooth settings.
    pub fn forget_bluetooth(&self) {
        self.person.key.take();
    }

    pub fn next_number(&self) -> u8 {
        let number = self.number.get();
        self.number.set(number.wrapping_add(16).max(1));
        number
    }

    /// Connects at the place `side`, does `work`, and disconnects.
    pub async fn meet<R>(
        &self,
        world: &World<'_>,
        side: usize,
        work: impl AsyncFnOnce(&App<'_>) -> R,
    ) -> R {
        let work = async |connection: &super::person::PhoneConnection<'_>| {
            let app = App::new(world, side, self);
            app.relay
                .replace(self.between.borrow().as_ref().map(|new| new()));
            // This radio takes no time. A real one needs at least 7.5 milliseconds for each answer, and meanwhile the
            // host tells the controller which addresses it knows. While it does that, it has room for three messages of
            // a pairing, and refuses the phone at the fourth.
            Timer::after_millis(5).await;
            app.is_secure.set(self.person.secure(connection).await);
            work(&app).await
        };
        self.person.meet(world.air, side, work).await
    }

    /// With the label code, and the ID of the device after it.
    pub async fn pair(&self, world: &World<'_>, side: usize) -> Result<Role, No> {
        self.meet(world, side, async |app| {
            app.start().await?;
            app.label_code().await
        })
        .await
    }

    /// As a phone that has paired before.
    pub async fn come_back(&self, world: &World<'_>, side: usize) -> Result<Role, No> {
        self.meet(world, side, async |app| {
            app.start().await?;
            app.phone_key().await
        })
        .await
    }

    /// As a phone that has this key.
    async fn come_back_with(
        &self,
        world: &World<'_>,
        side: usize,
        kept: &Kept,
    ) -> Result<Role, No> {
        self.tried.borrow_mut().push(kept.id);
        self.meet(world, side, async |app| {
            app.start().await?;
            app.phone_key_of(kept).await
        })
        .await
    }

    /// What the app does at each start: every key, and the label if none works. The person helps with the button, and with
    /// the Bluetooth settings if the device does not know the Bluetooth keys of the phone.
    pub async fn get_in(&self, world: &World<'_>, side: usize) -> (Result<Role, No>, How) {
        match self.with_keys(world, side, None).await {
            Some(role) => (Ok(role), How::Key),
            None => self.with_label(world, side).await,
        }
    }

    /// Tries each key once. One of the owner ends that. One of a user does not, because somebody between the two may have
    /// refused the key of the owner before. `is` is the role that the app has already, with the key in `kept`.
    pub async fn with_keys(
        &self,
        world: &World<'_>,
        side: usize,
        mut is: Option<Role>,
    ) -> Option<Role> {
        let mut keys = self.keys();
        if is.is_some() {
            keys.remove(0);
        }
        for kept in &keys {
            let mut got = self.come_back_with(world, side, kept).await;
            if got == Err(No::Silent) {
                self.forget_bluetooth();
                world.button().await;
                got = self.come_back_with(world, side, kept).await;
            }
            is = got.ok().or(is);
            if is == Some(Role::Owner) {
                break;
            }
        }
        is
    }

    /// The label, and then the keys once more, unless the phone is the owner. The device may have stored one of them since,
    /// and any refusal may come from somebody else.
    pub async fn with_label(&self, world: &World<'_>, side: usize) -> (Result<Role, No>, How) {
        let keys = self.keys().len();
        world.button().await;
        let mut got = self.pair(world, side).await;
        if got == Err(No::Silent) {
            // The phone kept Bluetooth keys that the device does not have.
            self.forget_bluetooth();
            world.button().await;
            got = self.pair(world, side).await;
        }
        if got != Ok(Role::Owner) {
            let is = self.with_keys(world, side, got.ok()).await;
            if is != got.ok() {
                return (is.ok_or(No::Silent), How::KeyAfterLabel);
            }
        }
        (got, How::Label(keys))
    }
}

/// Changes what the phone sends or gets: the value, and the bytes. An empty frame is lost.
pub type Change = Box<dyn FnMut(u8, &mut Vec<u8>)>;

/// One connection of the app.
pub struct App<'a> {
    talk: Talk<Radio<'a>>,
    /// The version of the messages of the product that it was made for.
    schema: [u8; 2],
    user: &'a User,
    /// What Welcome said.
    pub remembered: Cell<u8>,
}

/// The numbers of Service Changed and of the place to subscribe to it. They may never change.
const CHANGED: [u8; 2] = [10, 11];

impl<'a> Deref for App<'a> {
    type Target = Talk<Radio<'a>>;
    fn deref(&self) -> &Self::Target {
        &self.talk
    }
}

/// What carries the frames of a connection.
pub struct Radio<'a> {
    pub air: &'a Air,
    pub side: usize,
    pub is_secure: Cell<bool>,
    got: RefCell<VecDeque<Vec<u8>>>,
    /// How often the device said that its layout has changed.
    pub changes: Cell<usize>,
    /// The phone does not confirm that.
    pub is_rude: Cell<bool>,
    /// Frames whose answer from the host the app did not wait for.
    thrown: Cell<usize>,
    /// The last of them, as it went over the air.
    pub last_thrown: RefCell<Vec<u8>>,
    /// Somebody between the phone and the device.
    pub relay: RefCell<Option<Change>>,
    /// After so many packets, the connection breaks.
    pub breaks_after: Cell<Option<usize>>,
    pub packets: Cell<usize>,
    /// All bytes of the messages that went over the air, both ways.
    pub seen: RefCell<Vec<Vec<u8>>>,
    /// In milliseconds.
    pub longest_wait: Cell<u64>,
    /// How long the app waits for an answer.
    pub patience_ms: Cell<u64>,
    /// The longest message that the app takes, as it says in Hello.
    pub largest: Cell<u16>,
}

impl<'a> Radio<'a> {
    pub fn new(air: &'a Air, side: usize) -> Self {
        Self {
            air,
            side,
            is_secure: Cell::new(false),
            got: RefCell::default(),
            changes: Cell::new(0),
            is_rude: Cell::new(false),
            thrown: Cell::new(0),
            last_thrown: RefCell::default(),
            relay: RefCell::new(None),
            breaks_after: Cell::new(None),
            packets: Cell::new(0),
            seen: RefCell::default(),
            longest_wait: Cell::new(0),
            patience_ms: Cell::new(5_000),
            largest: Cell::new(512),
        }
    }

    pub fn is_connected(&self) -> bool {
        self.air.sides[self.side].connected.get() && !self.is_broken()
    }

    fn is_broken(&self) -> bool {
        self.breaks_after
            .get()
            .is_some_and(|most| self.packets.get() >= most)
    }

    fn count(&self) {
        self.packets.update(|n| n + 1);
    }

    /// Sends a message about values, whatever it is.
    pub fn say(&self, message: &[u8]) -> Result<(), No> {
        if !self.is_connected() {
            return Err(No::Silent);
        }
        self.air.send(self.side, VALUES, message);
        self.count();
        if self.is_broken() {
            return Err(No::Silent);
        }
        Ok(())
    }

    /// The next message about values.
    pub async fn hear(&self) -> Result<Vec<u8>, No> {
        let start = Instant::now();
        loop {
            if let Some(message) = self.got.borrow_mut().pop_front() {
                return Ok(message);
            }
            for mut message in self.air.values(self.side) {
                self.count();
                if message[0] == 0x1D {
                    assert_eq!(message, [0x1D, CHANGED[0], 0, 1, 0, 0xFF, 0xFF]);
                    self.changes.update(|n| n + 1);
                    if !self.is_rude.get() {
                        self.air.send(self.side, VALUES, &[0x1E]);
                    }
                    continue;
                }
                if message[0] == 0x1B {
                    if let Some(relay) = &mut *self.relay.borrow_mut() {
                        let mut frame = message.split_off(3);
                        relay(message[1], &mut frame);
                        if frame.is_empty() {
                            continue;
                        }
                        message.extend(frame);
                    }
                    self.seen.borrow_mut().push(message.clone());
                }
                if self.is_broken() {
                    return Err(No::Silent);
                }
                self.got.borrow_mut().push_back(message);
            }
            if self.got.borrow().is_empty() {
                if !self.is_connected() || start.elapsed().as_millis() > self.patience_ms.get() {
                    return Err(No::Silent);
                }
                Timer::after_micros(500).await;
            }
            self.longest_wait
                .set(self.longest_wait.get().max(start.elapsed().as_millis()));
        }
    }

    /// An answer of the host, with its first byte. Notifications that come between stay.
    async fn answer(&self) -> Result<Vec<u8>, No> {
        let mut others = Vec::new();
        let answer = loop {
            let message = self.hear().await?;
            if message[0] != 0x1B {
                break message;
            }
            others.push(message);
        };
        let mut got = self.got.borrow_mut();
        others.into_iter().rev().for_each(|m| got.push_front(m));
        Ok(answer)
    }

    /// The host has confirmed every request. A phone may send the next one only then.
    #[allow(dead_code, reason = "only `reconnect.rs` needs it")]
    pub fn may_throw(&self) -> bool {
        self.thrown.get() == 0
    }

    pub async fn subscribe(&self, value: u8, on: bool) -> Result<(), No> {
        self.say(&[0x12, value + 1, 0, on.into(), 0])?;
        assert_eq!(self.answer().await?, [0x13]);
        Ok(())
    }

    /// To Service Changed, as iPhones and Macs do.
    pub async fn subscribe_to_changes(&self, on: bool) -> Result<(), No> {
        self.say(&[0x12, CHANGED[1], 0, 2 * u8::from(on), 0])?;
        assert_eq!(self.answer().await?, [0x13]);
        Ok(())
    }

    /// Whether the device says that this phone has subscribed to it.
    pub async fn has_subscribed_to_changes(&self) -> bool {
        self.say(&[0x0A, CHANGED[1], 0]).unwrap();
        self.answer().await.unwrap() == [0x0B, 2, 0]
    }

    pub async fn mtu(&self, mtu: u8) -> Result<(), No> {
        self.say(&[2, mtu, 0])?;
        assert_eq!(self.answer().await?[0], 3);
        Ok(())
    }
}

impl Link for Radio<'_> {
    fn largest(&self) -> u16 {
        self.largest.get()
    }

    async fn write(&self, frame: &[u8]) -> Result<(), No> {
        let mut frame = frame.to_vec();
        if let Some(relay) = &mut *self.relay.borrow_mut() {
            relay(REQUEST, &mut frame);
        }
        if frame.is_empty() {
            return Ok(());
        }
        self.seen.borrow_mut().push(frame.clone());
        self.say(&[&[0x12, REQUEST, 0], &frame[..]].concat())?;
        let answer = self.answer().await?;
        assert_eq!(answer, [0x13]);
        Ok(())
    }

    async fn frame(&self) -> Result<(Value, Vec<u8>), No> {
        loop {
            let message = self.hear().await?;
            if message == [0x13] && self.thrown.get() > 0 {
                self.thrown.update(|n| n - 1);
                continue;
            }
            let [0x1B, from, 0, frame @ ..] = &message[..] else {
                panic!("not a notification: {message:?}");
            };
            let from = match *from {
                REPLY => Value::Reply,
                TELEMETRY => Value::Telemetry,
                other => panic!("{other}"),
            };
            return Ok((from, frame.into()));
        }
    }
}

impl<'a> App<'a> {
    pub fn new(world: &World<'_>, side: usize, user: &'a User) -> Self {
        let is_fan = world.fan.is_some();
        Self {
            talk: Talk::new(Radio::new(world.air, side), label::knows()),
            schema: if is_fan {
                fan::messages::VERSION
            } else {
                messages::VERSION
            },
            user,
            remembered: Cell::new(0),
        }
    }

    /// Everything up to Welcome.
    pub async fn start(&self) -> Result<(), No> {
        self.start_with(247).await
    }

    pub async fn start_with(&self, mtu: u8) -> Result<(), No> {
        self.mtu(mtu).await?;
        if !self.is_secure.get() {
            return Err(No::Silent);
        }
        self.subscribe(REPLY, true).await?;
        let welcome = self.hello(self.schema).await?;
        self.remembered.set(welcome[10]);
        Ok(())
    }

    /// Sends a sealed request that fits into one frame, and waits for nothing. Gives its number.
    pub fn throw(&self, group: u8, kind: u8, fields: &[u8]) -> Result<u16, No> {
        assert!(self.sealing.borrow().is_some(), "it has proved nothing");
        let (number, frames) = self.request(group, kind, fields)?;
        let [frame] = &frames[..] else {
            panic!("more than one frame");
        };
        self.last_thrown.replace(frame.clone());
        self.thrown.update(|n| n + 1);
        self.say(&[&[0x12, REQUEST, 0], &frame[..]].concat())?;
        Ok(number)
    }

    /// The whole proof of the label code.
    pub async fn label_code(&self) -> Result<Role, No> {
        self.label_code_with(|_| ()).await
    }

    pub async fn label_code_with(&self, change: impl FnOnce(&mut Knows)) -> Result<Role, No> {
        let number = self.user.next_number();
        let (confirm, shared, device) = self.label_share(number, change).await?;
        // The ID comes from the message. The proof covers it.
        let kept = Kept::from_label(&shared, device);
        // The app stores it before it sends the last message.
        self.user.maybe.borrow_mut().push(kept.clone());
        let keys = ProofKeys::from_label(&shared);
        let role = self.last_part(&confirm, &keys).await?;
        self.user.is_sure(&kept);
        self.get_device().await?;
        Ok(role_of(role))
    }

    /// The program of the device has to give the same ID that was in the proof.
    pub async fn get_device(&self) -> Result<(), No> {
        let device = self.ask(1, 2, &[]).await?;
        let kept = self.user.kept.borrow();
        let is_same = device[..16] == kept.as_ref().expect("it has paired").device;
        is_same.then_some(()).ok_or(No::Wrong)
    }

    /// The whole proof of a phone that comes back.
    pub async fn phone_key(&self) -> Result<Role, No> {
        let kept = self.user.kept.borrow().clone();
        self.phone_key_of(&kept.expect("it has never paired")).await
    }

    pub async fn phone_key_of(&self, kept: &Kept) -> Result<Role, No> {
        let number = [self.user.next_number(); 32];
        // An attacker goes on, and hears the same as an app with a wrong key.
        let Some(sure) = self.phone_key_share(kept, number).await? else {
            return match self.prove(&[0x11; 33]).await {
                Ok(_) => panic!("a phone without the key is in"),
                Err(no) => Err(no),
            };
        };
        self.user.is_sure(kept);
        let role = self.last_part(&sure.second_prove, &sure.keys()).await?;
        assert_eq!(role, sure.role);
        Ok(role_of(role))
    }
}

pub fn role_of(role: u8) -> Role {
    match role {
        1 => Role::User,
        2 => Role::Owner,
        _ => panic!("the role {role}"),
    }
}
