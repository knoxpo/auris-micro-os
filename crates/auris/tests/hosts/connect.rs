//! A device with the service of Auris Connect, written as a program would write it, and two phones.
//! Everything below the messages is the real Bluetooth host. Only for this computer.
//!
//! Most phones here write their bytes by hand, below their host, so that they can also be wrong.

use std::{
    cell::{Cell, RefCell},
    future::poll_fn,
    vec::Vec,
};

use auris::{
    bluetooth::{self, Bluetooth, Device, Link, Reason as Why},
    connect::{
        Connect, Desk, Ended, Next, Stage,
        protocol::{self, Answer, Frames, Joiner, MAX_FRAME},
    },
    embassy_futures::{
        join::join,
        select::{Either, select, select3},
    },
    embassy_time::{Duration, Instant, Timer},
};
use trouble_host::prelude::{
    Characteristic, Connection, DefaultPacketPool, GattClient, PacketPool, Uuid,
};

use super::hosts::{
    PhoneController, PhoneStack,
    air::{Air, Controller},
    boxed, connect, end, pair, with_host,
};

/// The messages of the example in the proposal.
#[rustfmt::skip]
#[allow(dead_code)]
#[path = "../../../protocol/tests/lamp/messages.rs"]
mod messages;

// The device.

#[bluetooth::device(name = "Connect", connections = 2)]
struct Test {
    connect: Connect,
    /// The product can have services of its own beside it.
    own: Own,
}

#[bluetooth::service(uuid = 0x180F)]
struct Own {
    #[value(uuid = 0x2A19, write_without_response)]
    number: u8,
}

/// No door is behind it. `tests/secured.rs` has one, and phones that prove themselves.
static DESK: Desk = Desk::new();

type TestDevice<'d, 'a> = Device<'d, Test, Controller<'a>>;
type Packet = <DefaultPacketPool as PacketPool>::Packet;

/// What the program has to say by itself.
#[derive(Clone, Copy, Default, PartialEq)]
enum Says {
    #[default]
    Nothing,
    /// The next thing is always ready.
    Always,
    /// One thing for each message of the phone, at the same moment.
    AfterEach,
}

/// A program can send a refusal to a phone without a proof, and nothing else. So this stands for all.
const SAID: u16 = 0x7777;

/// What the device has seen, and what the test makes it do.
#[derive(Default)]
struct Shared {
    /// How each connection has ended, and how long it was.
    ended: RefCell<Vec<(Ended, Duration)>>,
    own: RefCell<Vec<u8>>,
    /// The program waits for as long as it takes, and does not give up now and then.
    patient: Cell<bool>,
    says: Cell<Says>,
    /// The number of the last connection.
    last: Cell<u32>,
    /// Take all memory for packets when the next message is there.
    fill_memory: Cell<bool>,
    memory: RefCell<Vec<Packet>>,
}

impl Shared {
    fn take_memory(&self) {
        let all = std::iter::from_fn(DefaultPacketPool::allocate);
        self.memory.borrow_mut().extend(all);
    }

    /// Also takes the packets that become free later.
    async fn keep_memory_full(&self) -> ! {
        loop {
            self.take_memory();
            Timer::after_micros(100).await;
        }
    }

    async fn next_end(&self) -> (Ended, Duration) {
        loop {
            if !self.ended.borrow().is_empty() {
                return self.ended.borrow_mut().remove(0);
            }
            Timer::after_micros(100).await;
        }
    }
}

/// What the program would like to tell. It is never asked, because no phone has proved anything.
fn secret<'b>(
    _: &mut protocol::Connection,
    _: &'b mut [u8],
) -> Result<Option<&'b [u8]>, protocol::Why> {
    panic!("a phone without a proof gets something from the program");
}

/// Serves one phone after the other. Two of it run at once.
async fn serve(device: &TestDevice<'_, '_>, shared: &Shared) {
    loop {
        let phone = device.advertise().await.unwrap();
        let start = Instant::now();
        let mut session = device.connect.session(phone, messages::VERSION, &DESK);
        let number = session.connection().id();
        assert!(number > shared.last.replace(number), "used before");
        let said = Answer::refused(9, SAID, NOT_NOW, 0);
        // It had no room for this.
        let mut left = false;
        let ended = loop {
            if shared.says.get() == Says::Always {
                session.answer(&said);
            }
            assert_eq!(session.write(secret), Ok(false));
            assert_eq!(session.telemetry(secret), Ok(false));
            // Gives up now and then, as a program with other work would.
            let time = if shared.patient.get() {
                600_000_000
            } else {
                700
            };
            match select(session.next(), Timer::after_micros(time)).await {
                Either::Second(()) => {}
                Either::First(Next::Message) => {
                    if shared.fill_memory.take() {
                        // The confirmation goes out before, and gives its memory back.
                        Timer::after_millis(1).await;
                        shared.take_memory();
                    }
                    let asked = session.receive::<messages::Command>(|_| None);
                    assert_eq!(asked, None, "a request of a phone without a proof");
                    if shared.says.get() == Says::AfterEach {
                        assert!(!session.answer(&said), "the refusal still waits");
                        left = true;
                    }
                }
                Either::First(Next::Write(write)) => {
                    let number = write.get(&device.own.number).unwrap();
                    shared.own.borrow_mut().push(number);
                }
                Either::First(Next::Sent) => {
                    assert!(session.has_room());
                    assert!(shared.says.get() != Says::Nothing, "it has sent nothing");
                    if std::mem::take(&mut left) {
                        assert!(session.answer(&said));
                    }
                }
                Either::First(Next::Ended(ended)) => break ended,
            }
        };
        assert!(matches!(session.next().await, Next::Ended(again) if again == ended));
        assert!(!session.has_room());
        shared.ended.borrow_mut().push((ended, start.elapsed()));
    }
}

// The phones.

type Link1<'s> = Connection<'s, DefaultPacketPool>;

const HELLO: [u8; 10] = [0, 1, 1, 0, 1, 0, 1, 1, 0, 2];
const WELCOME: [u8; 11] = [0, 0x81, 1, 0, 1, 0, 1, 1, 0, 2, 0];
const MOST: usize = 244;

/// A connected phone whose messages about values are written by hand.
struct Hand<'s> {
    air: &'s Air,
    me: usize,
    link: Link1<'s>,
    /// Where phones write requests. The others follow.
    request: u16,
}

/// The number of the value for requests is the same on each connection.
const REQUEST: u16 = 16;

impl<'s> Hand<'s> {
    async fn connect(air: &'s Air, me: usize, stack: &'s PhoneStack<'_, '_>) -> Self {
        let link = connect(stack).await;
        air.0[me].by_hand.set(true);
        air.0[me].heard.replace(Some(Vec::new()));
        let request = REQUEST;
        Self {
            air,
            me,
            link,
            request,
        }
    }

    /// Connects, asks for this limit, pairs, and subscribes to the replies.
    async fn open(air: &'s Air, me: usize, stack: &'s PhoneStack<'_, '_>, mtu: u8) -> Self {
        let phone = Self::connect(air, me, stack).await;
        phone.say(&[2, mtu, 0]).await;
        assert_eq!(phone.hear().await[0], 3);
        assert!(pair(&phone.link).await);
        phone.subscribe().await;
        phone
    }

    /// The same, and says Hello.
    async fn welcomed(air: &'s Air, me: usize, stack: &'s PhoneStack<'_, '_>) -> Self {
        let phone = Self::open(air, me, stack, 251).await;
        assert_eq!(phone.ask(&HELLO, 244).await, WELCOME);
        phone
    }

    async fn subscribe(&self) {
        let [low, high] = (self.request + 3).to_le_bytes();
        self.say(&[0x12, low, high, 1, 0]).await;
        assert_eq!(self.hear().await, [0x13]);
    }

    fn is_connected(&self) -> bool {
        self.air.0[self.me].connected.get()
    }

    /// Sends a message about values, whatever it is.
    async fn say(&self, message: &[u8]) {
        let length = message.len() as u8;
        let connection = 0x3F + self.me as u8;
        let head = [2, connection, 0, length + 4, 0, length, 0, 4, 0];
        let packet = [&head, message].concat();
        let radio = Controller {
            air: self.air,
            me: self.me,
        };
        let sent = poll_fn(|cx| radio.poll_send(cx, &packet)).await;
        assert_eq!(sent, Ok(()));
    }

    /// The next message about values that has come, if there is one.
    fn heard(&self) -> Option<Vec<u8>> {
        let mut heard = self.air.0[self.me].heard.borrow_mut();
        let heard = heard.as_mut().unwrap();
        let at = heard.iter().position(|p| p[7..9] == [4, 0])?;
        Some(heard.remove(at)[9..].into())
    }

    async fn hear(&self) -> Vec<u8> {
        self.hear_within(Duration::from_secs(1))
            .await
            .expect("no answer")
    }

    async fn hear_within(&self, time: Duration) -> Option<Vec<u8>> {
        let end = Instant::now() + time;
        while Instant::now() < end {
            if let Some(message) = self.heard() {
                return Some(message);
            }
            Timer::after_micros(100).await;
        }
        None
    }

    async fn write_without_waiting(&self, frame: &[u8]) {
        let [low, high] = self.request.to_le_bytes();
        self.say(&[&[0x12, low, high], frame].concat()).await;
    }

    async fn write(&self, frame: &[u8]) {
        self.write_without_waiting(frame).await;
        assert_eq!(self.hear().await, [0x13]);
    }

    /// The next message on the value for replies. All answers here fit into one frame.
    async fn reply(&self) -> Vec<u8> {
        let heard = self.hear().await;
        let [low, high] = (self.request + 2).to_le_bytes();
        assert_eq!(heard[..3], [0x1B, low, high], "{heard:?}");
        assert!(heard.len() <= 23);
        let mut joiner = Joiner::<512>::new();
        let message = joiner.put(&heard[3..], 0).unwrap();
        message.expect("one frame").into()
    }

    /// Sends a message with at most so many bytes of it in each frame, and gives the answer.
    async fn ask(&self, message: &[u8], most: usize) -> Vec<u8> {
        for frame in cut(message, most) {
            self.write(&frame).await;
        }
        self.reply().await
    }

    /// Nothing more comes.
    async fn is_quiet(&self) -> bool {
        self.hear_within(Duration::from_millis(5)).await.is_none()
    }

    /// From now on, the phone takes one packet in each millisecond.
    async fn slow_link(&self) -> ! {
        let [device, phones @ ..] = &self.air.0;
        let phone = &phones[self.me - 1];
        phone.held.replace(Some(Vec::new()));
        loop {
            Timer::after_millis(1).await;
            let held = phone
                .held
                .borrow_mut()
                .as_mut()
                .and_then(|held| (!held.is_empty()).then(|| held.remove(0)));
            if let Some(packet) = held {
                device.event(&[4, 0x13, 5, 1, packet[1], 0, 1, 0]);
                phone.take(packet);
            }
        }
    }

    async fn close(self, shared: &Shared) {
        assert!(self.is_quiet().await, "more than one answer");
        self.link.disconnect();
        end(&self.link).await;
        self.air.0[self.me].by_hand.set(false);
        drop(self.link);
        let (ended, _) = shared.next_end().await;
        assert_eq!(ended, Ended::Disconnected(Why(0x13)));
    }

    /// The device disconnects it. Gives the reason and when.
    async fn closed(self, shared: &Shared) -> (Ended, Duration) {
        end(&self.link).await;
        assert!(!self.is_connected());
        self.air.0[self.me].by_hand.set(false);
        self.air.0[self.me].held.take();
        drop(self.link);
        shared.next_end().await
    }
}

/// Makes the frames without the code that the device uses.
fn cut(message: &[u8], most: usize) -> Vec<Vec<u8>> {
    let length = (message.len() as u16).to_le_bytes();
    let first = message.len().min(most).min(MOST - 3);
    let mut frames = vec![[&[0x80, length[0], length[1]], &message[..first]].concat()];
    for (n, part) in message[first..].chunks(most.min(MOST - 1)).enumerate() {
        frames.push([&[n as u8 + 1], part].concat());
    }
    frames
}

fn refused(group: u8, number: u16, reason: u8) -> Vec<u8> {
    let [low, high] = number.to_le_bytes();
    vec![group, 255, low, high, reason, 0, 0, 0, 0]
}
const UNKNOWN: u8 = 1;
const MALFORMED: u8 = 2;
const TOO_LARGE: u8 = 3;
const NOT_PROVED: u8 = 5;
const NOT_NOW: u8 = 13;

/// All that a test needs.
struct World<'w, 's, 'a, 't, 'b> {
    air: &'w Air,
    shared: &'w Shared,
    one: &'w PhoneStack<'s, 'a>,
    two: &'w PhoneStack<'t, 'b>,
}

impl World<'_, '_, '_, '_, '_> {
    /// Values can only be used over an encrypted connection, and nobody can wait there for ever.
    async fn without_encryption(&self) {
        let phone = Hand::connect(self.air, 1, self.one).await;
        for handle in [REQUEST, REQUEST + 3, REQUEST + 6] {
            let handle = handle as u8;
            phone.say(&[0x12, handle, 0, 1, 0]).await;
            assert_eq!(phone.hear().await, [1, 0x12, handle, 0, 5]);
        }
        let (ended, after) = phone.closed(self.shared).await;
        assert_eq!(ended, Ended::TooSlow(Stage::Encryption));
        assert_in(after, 30_000);
    }

    async fn hello(&self) {
        // The least, a bit more, and the most that the device takes.
        for mtu in [23, 100, 251] {
            for most in [1, 2, 7, 9, 10] {
                let phone = Hand::open(self.air, 1, self.one, mtu).await;
                assert_eq!(phone.ask(&HELLO, most).await, WELCOME);
                phone.close(self.shared).await;
            }
        }
    }

    /// As an app does it, with everything found by its UUID.
    async fn hello_with_a_host(&self) {
        let link = connect(self.one).await;
        type Client<'s, 'a> = GattClient<'s, PhoneController<'a>, DefaultPacketPool, 10>;
        let client = Client::new(self.one, &link).await.unwrap();
        let work = async {
            assert!(pair(&link).await);
            let uuid = |slot: u128| {
                let uuid = 0x69f30000_29fd_4372_ad4f_3aba0053171f_u128 + (slot << 96);
                Uuid::new_long(uuid.to_le_bytes())
            };
            let services = client.services_by_uuid(&uuid(1)).await.unwrap();
            let find = async |slot| -> Characteristic<[u8]> {
                let uuid = uuid(slot);
                let found = client.characteristic_by_uuid(&services[0], &uuid).await;
                found.unwrap()
            };
            let (request, reply, telemetry) = (find(2).await, find(3).await, find(4).await);
            assert_eq!(request.handle, REQUEST);
            use trouble_host::prelude::CharacteristicProp::{Notify, Write};
            assert_eq!(request.props, [Write].into());
            assert_eq!(reply.props, [Notify].into());
            assert_eq!(telemetry.props, [Notify].into());
            let mut replies = client.subscribe(&reply, false).await.unwrap();
            let mut value = [0; 20];
            for unreadable in [&request, &reply, &telemetry] {
                let read = client.read_characteristic(unreadable, &mut value).await;
                assert!(read.is_err());
            }
            let mut out = [0; MAX_FRAME];
            let mut frames = Frames::new(&HELLO, 248).unwrap();
            let frame = frames.next(&mut out).unwrap();
            client.write_characteristic(&request, frame).await.unwrap();
            let expected = [&[0x80, 11, 0], &WELCOME[..]].concat();
            assert_eq!(replies.next().await.as_ref(), expected);
        };
        let Either::Second(()) = select(client.task(), work).await else {
            panic!("the client has stopped");
        };
        link.disconnect();
        end(&link).await;
        drop(client);
        drop(link);
        self.shared.next_end().await;
    }

    async fn requests_before_hello(&self) {
        let phone = Hand::open(self.air, 1, self.one, 251).await;
        let set_light = [0x40, 1, 7, 0, 40, 0xF4, 1];
        assert_eq!(
            phone.ask(&set_light, 244).await,
            refused(0x40, 7, NOT_PROVED)
        );
        assert_eq!(
            phone.ask(&[1, 2, 8, 0], 244).await,
            refused(1, 8, NOT_PROVED)
        );
        assert_eq!(phone.ask(&[9, 2, 8, 0], 244).await, refused(9, 8, UNKNOWN));
        // None of them has used up the one Hello.
        assert_eq!(phone.ask(&HELLO, 244).await, WELCOME);
        assert_eq!(phone.ask(&HELLO, 244).await, refused(0, 1, NOT_NOW));
        phone.close(self.shared).await;
    }

    async fn everything_without_a_proof(&self) {
        let phone = Hand::welcomed(self.air, 1, self.one).await;
        let known = [(1, 2), (1, 3), (1, 4), (2, 1), (3, 1), (3, 2), (0x40, 1)];
        let mut number = 1;
        for group in 0..=255 {
            // Of the groups that do not exist, only some kinds, because the phone has a minute.
            let all = group < 6 || (0x3E..0x45).contains(&group);
            for kind in (0..=255).step_by(if all { 1 } else { 50 }) {
                if (group, kind) == (1, 1) {
                    // The door answers a part of a proof, and there is none here.
                    continue;
                }
                number += 1;
                let reason = match (group, kind) {
                    (0, 1) => NOT_NOW,
                    other if known.contains(&other) => NOT_PROVED,
                    _ => UNKNOWN,
                };
                let [low, high] = u16::to_le_bytes(number);
                let answer = phone.ask(&[group, kind, low, high, 0, 0, 0, 0], 244).await;
                assert_eq!(answer, refused(group, number, reason), "{group:#x} {kind}");
            }
        }
        phone.close(self.shared).await;
    }

    async fn wrong_frames(&self) {
        // `[]` stands for no answer.
        let malformed = &refused(0, 0, MALFORMED)[..];
        let too_large = &refused(0x40, 7, TOO_LARGE)[..];
        let unknown = &refused(5, 3, UNKNOWN)[..];
        let steps: [&[(&[u8], &[u8])]; 9] = [
            // One in the middle, and what still belongs to it.
            &[(&[1, 5], malformed), (&[2, 5], &[]), (&[3], &[])],
            // The second one is missing.
            &[
                (&[0x80, 9, 0, 5], &[]),
                (&[2, 1], malformed),
                (&[3, 1], &[]),
            ],
            // The second one comes twice.
            &[
                (&[0x80, 9, 0, 5], &[]),
                (&[1, 1], &[]),
                (&[1, 1], malformed),
                (&[2, 1], &[]),
            ],
            // Sealed, no kind of frame, and nothing at all.
            &[(&[0xC0, 4, 0, 5, 1, 3, 0], malformed)],
            &[(&[0x40, 4, 0], malformed), (&[], malformed)],
            // Without a part of the message, and with too much of it.
            &[(&[0x80, 9, 0], malformed)],
            &[(&[0x80, 4, 0, 5, 1, 3, 0, 9], malformed)],
            // Too large, with the start of a command.
            &[(&[0x80, 1, 2, 0x40, 1, 7, 0], too_large), (&[1, 1], &[])],
            // A new message in the middle of one drops the old one.
            &[
                (&[0x80, 9, 0, 0x40], &[]),
                (&[0x80, 4, 0, 5, 1, 3, 0], unknown),
            ],
        ];
        let phone = Hand::welcomed(self.air, 1, self.one).await;
        for steps in steps {
            for (frame, answer) in steps {
                phone.write(frame).await;
                if !answer.is_empty() {
                    assert_eq!(phone.reply().await, *answer, "{frame:?}");
                }
                assert!(phone.is_quiet().await, "{frame:?}");
            }
            // The next message is not harmed.
            assert_eq!(phone.ask(&[5, 1, 3, 0], 2).await, unknown);
        }
        // Too long after the one before.
        phone.write(&[0x80, 4, 0, 5]).await;
        Timer::after_millis(5_100).await;
        phone.write(&[1, 1, 3, 0]).await;
        assert_eq!(phone.reply().await, malformed);
        phone.close(self.shared).await;
    }

    /// The largest message, and four that do not wait for each other.
    async fn many_frames(&self) {
        for mtu in [23, 251] {
            let phone = Hand::open(self.air, 1, self.one, mtu).await;
            assert_eq!(phone.ask(&HELLO, 244).await, WELCOME);
            let mut large = [7; 512];
            large[..4].copy_from_slice(&[5, 1, 9, 0]);
            let most = usize::from(mtu) - 6;
            assert_eq!(phone.ask(&large, most).await, refused(5, 9, UNKNOWN));
            for number in 10..14 {
                let frame = [0x80, 4, 0, 5, 1, number, 0];
                phone.write_without_waiting(&frame).await;
            }
            // Each is confirmed before its answer, and the answers come in the same order.
            for number in 10..14 {
                assert_eq!(phone.hear().await, [0x13]);
                assert_eq!(phone.reply().await, refused(5, number, UNKNOWN));
            }
            // The device sees all of these at once, and one is broken.
            self.air.0[0].slow.set(true);
            for frame in [
                &[0x80, 4, 0, 5, 1, 20, 0][..],
                &[1, 1],
                &[0x80, 4, 0, 5, 1, 21, 0],
            ] {
                phone.write_without_waiting(frame).await;
            }
            self.air.0[0].slow.set(false);
            self.air.0[0].wake();
            for answer in [
                refused(5, 20, UNKNOWN),
                refused(0, 0, MALFORMED),
                refused(5, 21, UNKNOWN),
            ] {
                assert_eq!(phone.hear().await, [0x13]);
                assert_eq!(phone.reply().await, answer);
            }
            phone.close(self.shared).await;
        }
    }

    /// Their frames take turns, and each phone gets only its own answers.
    async fn two_phones(&self) {
        let one = Hand::open(self.air, 1, self.one, 23).await;
        let two = Hand::open(self.air, 2, self.two, 251).await;
        for (a, b) in cut(&HELLO, 1).iter().zip(cut(&HELLO, 1)) {
            one.write(a).await;
            two.write(&b).await;
        }
        assert_eq!(one.reply().await, WELCOME);
        assert_eq!(two.reply().await, WELCOME);
        // Only one of them is in the middle of a message now.
        one.write(&[0x80, 4, 0, 5]).await;
        assert_eq!(two.ask(&[5, 1, 6, 0], 9).await, refused(5, 6, UNKNOWN));
        two.write(&[1, 1, 1, 0]).await;
        assert_eq!(two.reply().await, refused(0, 0, MALFORMED));
        one.write(&[1, 1, 7, 0]).await;
        assert_eq!(one.reply().await, refused(5, 7, UNKNOWN));
        one.close(self.shared).await;
        assert_eq!(two.ask(&[5, 1, 8, 0], 9).await, refused(5, 8, UNKNOWN));
        two.close(self.shared).await;
    }

    /// Phone 2 goes on while phone 1 waits in one stage.
    async fn silent(&self) {
        self.shared.patient.set(true);
        for stage in [Stage::Encryption, Stage::Hello, Stage::Proof] {
            let one = match stage {
                Stage::Encryption => Hand::connect(self.air, 1, self.one).await,
                Stage::Hello => Hand::open(self.air, 1, self.one, 251).await,
                Stage::Proof => {
                    // Slow, but still in time.
                    let phone = Hand::open(self.air, 1, self.one, 251).await;
                    Timer::after_millis(4_900).await;
                    assert_eq!(phone.ask(&HELLO, 244).await, WELCOME);
                    phone
                }
            };
            let start = Instant::now();
            Timer::after_millis(1_000).await;
            let two = Hand::welcomed(self.air, 2, self.two).await;
            let gone = Cell::new(false);
            let silent = async {
                let (ended, _) = one.closed(self.shared).await;
                gone.set(true);
                (ended, start.elapsed())
            };
            let busy = async {
                while !gone.get() {
                    assert_eq!(two.ask(&[5, 1, 8, 0], 9).await, refused(5, 8, UNKNOWN));
                    Timer::after_millis(200).await;
                }
            };
            let ((ended, after), ()) = join(silent, busy).await;
            assert_eq!(ended, Ended::TooSlow(stage));
            let limit = match stage {
                Stage::Encryption => 30_000,
                Stage::Hello => 5_000,
                Stage::Proof => 60_000,
            };
            assert_in(after, limit);
            // The place is free again, and the other phone is still there.
            let again = Hand::welcomed(self.air, 1, self.one).await;
            assert_eq!(two.ask(&[5, 1, 9, 0], 9).await, refused(5, 9, UNKNOWN));
            again.close(self.shared).await;
            two.close(self.shared).await;
        }
        self.shared.patient.set(false);
    }

    /// A phone gets no more time by frames that lead to nothing, or by more messages.
    async fn never_silent(&self) {
        let phone = Hand::open(self.air, 1, self.one, 251).await;
        let start = Instant::now();
        while phone.is_connected() {
            phone.write_without_waiting(&[0x80, 9, 0, 5]).await;
            phone.write_without_waiting(&[1, 5]).await;
            phone.write_without_waiting(&[0x80, 4, 0, 5, 1, 1, 0]).await;
            Timer::after_millis(20).await;
        }
        let (ended, _) = phone.closed(self.shared).await;
        assert_eq!(ended, Ended::TooSlow(Stage::Hello));
        assert_in(start.elapsed(), 5_000);

        let phone = Hand::welcomed(self.air, 1, self.one).await;
        let start = Instant::now();
        while phone.is_connected() {
            phone
                .write_without_waiting(&[&[0x80, 10, 0], &HELLO[..]].concat())
                .await;
            Timer::after_millis(250).await;
        }
        let (ended, _) = phone.closed(self.shared).await;
        assert_eq!(ended, Ended::TooSlow(Stage::Proof));
        assert_in(start.elapsed(), 60_000);
    }

    /// The phone takes nothing for a while, but not for too long. Meanwhile its answers wait, and none is lost.
    async fn reads_late(&self) {
        let phone = Hand::welcomed(self.air, 1, self.one).await;
        for patient in [true, false] {
            self.shared.patient.set(patient);
            self.air.0[1].held.replace(Some(Vec::new()));
            for number in 1..=6 {
                // Some are broken.
                let frame: &[u8] = match number % 3 {
                    0 => &[1, 1],
                    _ => &[0x80, 4, 0, 5, 1, number, 0],
                };
                phone.write_without_waiting(frame).await;
                Timer::after_millis(1).await;
            }
            Timer::after_millis(3_900).await;
            assert!(phone.is_quiet().await);
            self.takes_again(1);
            for number in 1..=6_u8 {
                assert_eq!(phone.hear().await, [0x13]);
                let answer = match number % 3 {
                    0 => refused(0, 0, MALFORMED),
                    _ => refused(5, number.into(), UNKNOWN),
                };
                assert_eq!(phone.reply().await, answer);
            }
        }
        phone.close(self.shared).await;
        self.shared.patient.set(false);
    }

    /// The phone takes what waits for it, and everything that comes from now on.
    fn takes_again(&self, me: usize) {
        let device = &self.air.0[0];
        for packet in self.air.0[me].held.take().unwrap() {
            device.event(&[4, 0x13, 5, 1, packet[1], 0, 1, 0]);
            self.air.0[me].take(packet);
        }
    }

    /// Asks again and again until `gone`. Gives how often. Each answer comes at once.
    async fn is_served(&self, phone: &Hand<'_>, gone: &Cell<bool>) -> u32 {
        let mut asked = 0;
        while !gone.get() {
            let start = Instant::now();
            assert_eq!(phone.ask(&[5, 1, 9, 0], 9).await, refused(5, 9, UNKNOWN));
            assert!(start.elapsed() < Duration::from_millis(5), "it had to wait");
            asked += 1;
            Timer::after_millis(20).await;
        }
        asked
    }

    /// Phone 1 asks and takes no answer. Phone 2 notices nothing of it.
    async fn never_reads(&self) {
        // The program sees all of the first five. Of more, Bluetooth allows none without waiting.
        for (patient, requests, limit) in [
            (true, 5, 4_000),
            (false, 5, 4_000),
            (true, u32::MAX, 20),
            (false, u32::MAX, 20),
        ] {
            self.shared.patient.set(patient);
            let one = Hand::welcomed(self.air, 1, self.one).await;
            let two = Hand::welcomed(self.air, 2, self.two).await;
            self.air.0[1].held.replace(Some(Vec::new()));
            let (start, gone) = (Instant::now(), Cell::new(false));
            let first = async {
                let mut sent = 0;
                while one.is_connected() {
                    if sent < requests {
                        one.write_without_waiting(&[0x80, 4, 0, 5, 1, 1, 0]).await;
                        sent += 1;
                    }
                    Timer::after_millis(1).await;
                }
                assert!(one.heard().is_none());
                let (ended, _) = one.closed(self.shared).await;
                assert_eq!(ended, Ended::Stuck);
                assert_in(start.elapsed(), limit);
                gone.set(true);
            };
            let (_, asked) = join(first, self.is_served(&two, &gone)).await;
            assert!(asked > 0);
            two.close(self.shared).await;
        }
        self.shared.patient.set(false);
    }

    /// Phone 1 has not paired, only reads the name of the device, and takes no answer. It is the one that has to
    /// go, long before the time for its encryption is over, and the good phone 2 stays.
    async fn reads_without_pairing(&self) {
        for patient in [true, false] {
            self.shared.patient.set(patient);
            let two = Hand::welcomed(self.air, 2, self.two).await;
            let one = Hand::connect(self.air, 1, self.one).await;
            let (start, gone) = (Instant::now(), Cell::new(false));
            self.air.0[1].held.replace(Some(Vec::new()));
            for _ in 0..7 {
                one.say(&[0x0A, 3, 0]).await;
                Timer::after_millis(1).await;
            }
            let first = async {
                let (ended, _) = one.closed(self.shared).await;
                assert_eq!(ended, Ended::Stuck);
                assert_in(start.elapsed(), 4_000);
                gone.set(true);
            };
            join(first, self.is_served(&two, &gone)).await;
            let one = Hand::welcomed(self.air, 1, self.one).await;
            one.close(self.shared).await;
            two.close(self.shared).await;
        }
        self.shared.patient.set(false);
    }

    /// The phone goes out of reach at any moment. The session says so at once, with the reason, and the place is
    /// free.
    async fn goes_away(&self) {
        for (patient, says, requests, after) in [
            (true, Says::Nothing, 0, 0),
            (true, Says::Nothing, 1, 0),
            (true, Says::Nothing, 1, 2),
            // One confirmation, one answer, one more confirmation, and then a write waits for room.
            (true, Says::Nothing, 3, 10),
            (true, Says::Nothing, 5, 3_000),
            // The program always has something to send, and a write waits for its turn.
            (true, Says::Always, 0, 10),
            (true, Says::Always, 2, 3_000),
            (false, Says::Nothing, 5, 100),
            (false, Says::Always, 2, 100),
        ] {
            let phone = Hand::welcomed(self.air, 1, self.one).await;
            self.shared.patient.set(patient);
            self.shared.says.set(says);
            self.air.0[1].held.replace(Some(Vec::new()));
            // The program notices the new settings.
            phone.write_without_waiting(&[0x80, 4, 0, 5, 1, 9, 0]).await;
            Timer::after_micros(100).await;
            for _ in 0..requests {
                phone.write_without_waiting(&[0x80, 4, 0, 5, 1, 9, 0]).await;
            }
            Timer::after_millis(after).await;
            let start = Instant::now();
            self.breaks_off(1);
            let (ended, _) = phone.closed(self.shared).await;
            assert_eq!(ended, Ended::Disconnected(Why(0x08)));
            assert!(start.elapsed() < Duration::from_millis(5));
            self.shared.says.set(Says::Nothing);
            self.shared.patient.set(false);
        }
        let again = Hand::welcomed(self.air, 1, self.one).await;
        again.close(self.shared).await;
        assert_eq!(packets(), DefaultPacketPool::capacity());
    }

    /// Both sides have not heard from each other for too long.
    fn breaks_off(&self, me: usize) {
        let (device, phone) = (&self.air.0[0], &self.air.0[me]);
        phone.connected.set(false);
        for side in [device, phone] {
            side.event(&[4, 0x05, 4, 0, 0x3F + me as u8, 0, 0x08]);
        }
    }

    /// The device ends the connection, and the phone does not confirm it. Its place stays taken, but
    /// everything else goes on.
    async fn ignores_the_end(&self) {
        self.shared.patient.set(true);
        let one = Hand::connect(self.air, 1, self.one).await;
        self.air.0[1].ignores_end.set(true);
        Timer::after_secs(29).await;
        let (ended, after) = self.shared.next_end().await;
        assert_eq!(ended, Ended::TooSlow(Stage::Encryption));
        assert_in(after, 30_000);
        for _ in 0..3 {
            assert!(one.is_connected());
            let two = Hand::welcomed(self.air, 2, self.two).await;
            Timer::after_secs(10).await;
            assert_eq!(two.ask(&[5, 1, 9, 0], 9).await, refused(5, 9, UNKNOWN));
            two.close(self.shared).await;
        }
        self.air.0[1].ignores_end.set(false);
        self.breaks_off(1);
        end(&one.link).await;
        self.air.0[1].by_hand.set(false);
        drop(one);
        // Both places are free.
        let one = Hand::welcomed(self.air, 1, self.one).await;
        let two = Hand::welcomed(self.air, 2, self.two).await;
        one.close(self.shared).await;
        two.close(self.shared).await;
        self.shared.patient.set(false);
    }

    /// The program always has the next thing to send, and the phone the next request. Both get their turn.
    async fn take_turns(&self) {
        for patient in [false, true] {
            for most_open in [1, 4] {
                let phone = Hand::welcomed(self.air, 1, self.one).await;
                self.shared.says.set(Says::Always);
                let (mut said, mut answered, mut confirmed) = (0_u32, 0, 0);
                let work = async {
                    // The program begins.
                    Timer::after_millis(20).await;
                    self.shared.patient.set(patient);
                    Timer::after_millis(20).await;
                    let (end, mut open) = (Instant::now() + Duration::from_millis(400), 0);
                    while Instant::now() < end {
                        while open < most_open {
                            phone.write_without_waiting(&[0x80, 4, 0, 5, 1, 9, 0]).await;
                            open += 1;
                        }
                        let heard = phone.hear().await;
                        let answer = refused(5, 9, UNKNOWN);
                        if heard == [0x13] {
                            confirmed += 1;
                        } else if heard[6..] == answer {
                            answered += 1;
                            open -= 1;
                        } else {
                            assert_eq!(heard[6..], refused(9, SAID, NOT_NOW));
                            said += 1;
                        }
                    }
                };
                let Either::First(()) = select(work, phone.slow_link()).await;
                println!("  said {said}, answered {answered}, confirmed {confirmed}");
                // About 20 packets are always on their way, so each request takes 20 ms.
                assert!(said > 100 && answered > 15 * most_open);
                assert!(confirmed >= answered, "a confirmation is lost");
                self.shared.says.set(Says::Nothing);
                self.shared.patient.set(false);
                // What still waits is of no interest.
                phone.link.disconnect();
                let (ended, _) = phone.closed(self.shared).await;
                assert_eq!(ended, Ended::Disconnected(Why(0x13)));
            }
        }
    }

    /// The program is told when there is room, also if it was the session itself that took the place.
    async fn room_after_an_answer(&self) {
        let phone = Hand::welcomed(self.air, 1, self.one).await;
        self.shared.patient.set(true);
        self.shared.says.set(Says::AfterEach);
        for number in 1..=3 {
            let answer = phone.ask(&[5, 1, number, 0], 9).await;
            assert_eq!(answer, refused(5, number.into(), UNKNOWN));
            assert_eq!(phone.reply().await, refused(9, SAID, NOT_NOW));
            assert!(phone.is_quiet().await);
        }
        phone.close(self.shared).await;
        self.shared.says.set(Says::Nothing);
        self.shared.patient.set(false);
    }

    /// Without a subscription, nobody would hear the answer. So the device takes nothing, and says why. The one
    /// Hello is still there.
    async fn not_subscribed(&self) {
        let phone = Hand::connect(self.air, 1, self.one).await;
        assert!(pair(&phone.link).await);
        let hello = [&[0x80, 10, 0], &HELLO[..]].concat();
        let improper = [1, 0x12, REQUEST as u8, 0, 0xFD];
        // Telemetry does not count.
        let subscribe = async |to: u16, on| {
            phone.say(&[0x12, to as u8, 0, on, 0]).await;
            assert_eq!(phone.hear().await, [0x13]);
        };
        for _ in 0..2 {
            phone.write_without_waiting(&hello).await;
            assert_eq!(phone.hear().await, improper);
            assert!(phone.is_quiet().await);
            subscribe(REQUEST + 6, 1).await;
        }
        phone.subscribe().await;
        assert!(phone.is_quiet().await);
        // The first half of a message is of no use after the subscription has ended.
        phone.write(&[0x80, 10, 0, 0, 1]).await;
        subscribe(REQUEST + 3, 0).await;
        phone.write_without_waiting(&[1, 1, 0]).await;
        assert_eq!(phone.hear().await, improper);
        phone.subscribe().await;
        assert_eq!(phone.ask(&HELLO, 9).await, WELCOME);
        assert_eq!(phone.ask(&HELLO, 9).await, refused(0, 1, NOT_NOW));
        phone.close(self.shared).await;
    }

    /// The next connection of the same phone knows nothing of the one before.
    async fn breaks(&self) {
        let frames = cut(&HELLO, 3);
        for sent in 0..=frames.len() {
            for by_device in [false, true] {
                let phone = Hand::open(self.air, 1, self.one, 251).await;
                for frame in &frames[..sent] {
                    phone.write(frame).await;
                }
                if sent == frames.len() {
                    assert_eq!(phone.reply().await, WELCOME);
                }
                if by_device {
                    // Without this, the test gives up 7,000 times in the time that only passes here.
                    self.shared.patient.set(true);
                    let (ended, _) = phone.closed(self.shared).await;
                    self.shared.patient.set(false);
                    assert!(matches!(ended, Ended::TooSlow(_)));
                } else {
                    phone.close(self.shared).await;
                }
                let phone = Hand::open(self.air, 1, self.one, 251).await;
                if let Some(next) = frames.get(sent.max(1)) {
                    phone.write(next).await;
                    assert_eq!(phone.reply().await, refused(0, 0, MALFORMED));
                }
                assert_eq!(phone.ask(&HELLO, 9).await, WELCOME);
                phone.close(self.shared).await;
            }
        }
    }

    /// The host has no memory for a packet while the answer waits.
    async fn full_memory(&self) {
        // Soon there is some again.
        let one = Hand::open(self.air, 1, self.one, 251).await;
        self.shared.fill_memory.set(true);
        one.write(&[&[0x80, 10, 0], &HELLO[..]].concat()).await;
        let quiet = one.hear_within(Duration::from_secs(3));
        let Either::First(None) = select(quiet, self.shared.keep_memory_full()).await else {
            panic!("an answer without memory");
        };
        assert!(!self.shared.memory.take().is_empty());
        assert_eq!(one.reply().await, WELCOME);
        assert_eq!(one.ask(&[5, 1, 9, 0], 9).await, refused(5, 9, UNKNOWN));

        // It stays full. The other phone asks nothing meanwhile, and works afterwards.
        let two = Hand::welcomed(self.air, 2, self.two).await;
        self.shared.fill_memory.set(true);
        let start = Instant::now();
        one.write(&[0x80, 4, 0, 5, 1, 9, 0]).await;
        let full = self.shared.keep_memory_full();
        let Either::First((ended, _)) = select(one.closed(self.shared), full).await;
        assert_eq!(ended, Ended::Stuck);
        assert_in(start.elapsed(), 5_000);
        assert!(!self.shared.memory.take().is_empty());
        assert_eq!(two.ask(&[5, 1, 9, 0], 9).await, refused(5, 9, UNKNOWN));
        let again = Hand::welcomed(self.air, 1, self.one).await;
        again.close(self.shared).await;
        two.close(self.shared).await;
        assert_eq!(packets(), DefaultPacketPool::capacity());
    }

    /// The program gets what the phone writes to other services.
    async fn another_service(&self) {
        let phone = Hand::welcomed(self.air, 1, self.one).await;
        // After the values of Connect: the next service, its value and then the bytes.
        let handle = (REQUEST + 9) as u8;
        phone.write(&[0x80, 4, 0, 5]).await;
        phone.say(&[0x52, handle, 0, 33]).await;
        phone.write(&[1, 1, 3, 0]).await;
        assert_eq!(phone.reply().await, refused(5, 3, UNKNOWN));
        assert_eq!(self.shared.own.take(), [33]);
        phone.close(self.shared).await;
    }
}

/// How many packets have no owner.
fn packets() -> usize {
    std::iter::from_fn(DefaultPacketPool::allocate)
        .collect::<Vec<Packet>>()
        .len()
}

fn assert_in(time: Duration, limit: u64) {
    let ms = time.as_millis();
    assert!(
        (limit - 20..limit + 50).contains(&ms),
        "{ms} ms, not {limit}"
    );
}

/// Says what fails, and how long it took on the clock of the simulation.
async fn step(name: &str, work: impl Future<Output = ()>) {
    let start = Instant::now();
    println!("{name}");
    work.await;
    println!("  {} ms", start.elapsed().as_millis());
}

/// Panics if anything is not as it should be.
pub async fn run() {
    let air = Air::default();
    let shared = Shared::default();
    let bluetooth = Bluetooth::new(Controller { air: &air, me: 0 });
    let work = async |device: &TestDevice<'_, '_>| {
        device.allow_pairing_until(Instant::MAX);
        let phones = with_host(&air, 1, async |one| {
            let second = with_host(&air, 2, async |two| {
                let world = World {
                    air: &air,
                    shared: &shared,
                    one,
                    two,
                };
                step("without_encryption", boxed(|| world.without_encryption())).await;
                step("hello", boxed(|| world.hello())).await;
                step("hello_with_a_host", boxed(|| world.hello_with_a_host())).await;
                step(
                    "requests_before_hello",
                    boxed(|| world.requests_before_hello()),
                )
                .await;
                step(
                    "everything_without_a_proof",
                    boxed(|| world.everything_without_a_proof()),
                )
                .await;
                step("wrong_frames", boxed(|| world.wrong_frames())).await;
                step("many_frames", boxed(|| world.many_frames())).await;
                step("two_phones", boxed(|| world.two_phones())).await;
                step("silent", boxed(|| world.silent())).await;
                step("never_silent", boxed(|| world.never_silent())).await;
                step("reads_late", boxed(|| world.reads_late())).await;
                step("never_reads", boxed(|| world.never_reads())).await;
                step(
                    "reads_without_pairing",
                    boxed(|| world.reads_without_pairing()),
                )
                .await;
                step("goes_away", boxed(|| world.goes_away())).await;
                step("ignores_the_end", boxed(|| world.ignores_the_end())).await;
                step("take_turns", boxed(|| world.take_turns())).await;
                step(
                    "room_after_an_answer",
                    boxed(|| world.room_after_an_answer()),
                )
                .await;
                step("not_subscribed", boxed(|| world.not_subscribed())).await;
                step("breaks", boxed(|| world.breaks())).await;
                step("another_service", boxed(|| world.another_service())).await;
                step("full_memory", boxed(|| world.full_memory())).await;
            });
            boxed(|| second).await;
        });
        let phones = boxed(|| phones);
        select3(serve(device, &shared), serve(device, &shared), phones).await;
    };
    boxed(|| Test::run(bluetooth, work)).await.unwrap();
    assert!(shared.ended.take().is_empty());

    // The advertisement of the proposal, byte for byte.
    let [shown, told] = air.0[0].shown.take();
    let expected = [
        0x02, 0x01, 0x06, 0x11, 0x06, 0x1F, 0x17, 0x53, 0x00, 0xBA, 0x3A, 0x4F, 0xAD, 0x72, 0x43,
        0xFD, 0x29, 0x01, 0x00, 0xF3, 0x69,
    ];
    assert_eq!(shown, expected);
    assert_eq!(told, *b"\x08\x09Connect");
}
