//! The phone, with a real Bluetooth host. All its proofs are fixed messages, so it calculates nothing but the sealing.

use core::sync::atomic::Ordering::Relaxed;

use auris::{
    connect::protocol::{Frames, Joiner, MAX_FRAME, auris::Reason},
    embassy_futures::select::{Either, select},
    embassy_time::{Duration, Instant, Timer},
    println,
};
use auris_bluetooth::Hci;
use auris_seal::{Characteristic as On, SEALED_MAX, Sealing, Side};
use heapless::Vec;
use trouble_host::prelude::*;

use super::{
    BUTTON, LEFT, LONGEST_WAIT, WATCHES,
    air::{Air, Controller, address},
    check,
    known::Proof,
    left, messages,
    reconnect::Kept,
    secrets,
    values::*,
};

type PhoneController = ExternalController<&'static Hci<Controller<'static>>, 1>;
type Client<'s> = GattClient<'s, PhoneController, DefaultPacketPool, 10>;
type Heard<'s> = NotificationListener<'s, 512>;

pub struct Phone {
    air: &'static Air,
    key: Option<BondInformation>,
}

/// One connection.
pub struct App<'a, 's> {
    client: &'a Client<'s>,
    link: &'a Connection<'s, DefaultPacketPool>,
    request: Characteristic<[u8]>,
    heard: Heard<'a>,
    replies: Joiner<512>,
    sealing: Sealing,
    number: u16,
    /// The last frame, if it is a short one.
    last: Vec<u8, 64>,
}

const DEVICE_INFORMATION: [u8; 2] = [1, 2];
const PROVE: [u8; 2] = [1, 1];
const PROVED: [u8; 2] = [1, 0x82];

fn uuid(slot: u128) -> Uuid {
    let uuid = 0x69f30000_29fd_4372_ad4f_3aba0053171f_u128 + (slot << 96);
    Uuid::new_long(uuid.to_le_bytes())
}

impl Phone {
    pub fn new(air: &'static Air) -> Self {
        Self { air, key: None }
    }

    /// The key that encrypts its connections.
    pub fn bluetooth_key(&self) -> secrets::BluetoothKey {
        let key = self.key.as_ref().expect("it has paired in Bluetooth");
        secrets::BluetoothKey::new(key.ltk.to_le_bytes())
    }

    /// Connects, encrypts, does `work`, and disconnects. Without a key, the person has removed the device in the Bluetooth
    /// settings. Says whether `work` came to its end. Otherwise the device has ended the connection before.
    pub async fn meet(&mut self, work: impl AsyncFnOnce(&mut App<'_, '_>)) -> bool {
        let hci = Hci::new(Controller {
            air: self.air,
            me: 1,
        });
        // SAFETY: nothing keeps it for longer than this function, where it does not move.
        let hci: &'static Hci<_> = unsafe { &*(&raw const hci) };
        hci.allow_pairing_until(Instant::MAX);
        let mut resources: HostResources<_, DefaultPacketPool, 1, 0, 1, 2> = HostResources::new();
        let stack = trouble_host::new(PhoneController::new(hci), &mut resources).build();
        if let Some(key) = &self.key {
            stack.add_bond_information(key.clone()).unwrap();
        }
        let config = ConnectConfig {
            connect_params: Default::default(),
            scan_config: ScanConfig {
                filter_accept_list: &[Address::new(AddrKind::PUBLIC, BdAddr::new(address(0)))],
                ..Default::default()
            },
        };
        let mut runner = stack.runner();
        let all = async {
            BUTTON.signal(());
            Timer::after_millis(20).await;
            let link = stack.central().connect(&config).await.unwrap();
            link.set_bondable(true).unwrap();
            // As over the radio, where the first answer takes at least this long.
            Timer::after_millis(20).await;
            link.request_security().unwrap();
            loop {
                match link.next().await {
                    ConnectionEvent::PairingComplete { bond, .. } => {
                        self.key = bond.filter(|bond| bond.is_bonded).or(self.key.take());
                        break;
                    }
                    ConnectionEvent::Encrypted { bond: Some(_), .. } => break,
                    ConnectionEvent::PairingFailed(why) => panic!("no pairing: {why:?}"),
                    ConnectionEvent::Disconnected { reason } => panic!("disconnected: {reason:?}"),
                    _ => {}
                }
            }
            assert!(self.key.is_some(), "Bluetooth keeps the keys");
            let client = Client::new(&stack, &link).await.unwrap();
            let talk = async {
                let services = client.services_by_uuid(&uuid(1)).await.unwrap();
                let find = async |slot| -> Characteristic<[u8]> {
                    let found = client
                        .characteristic_by_uuid(&services[0], &uuid(slot))
                        .await;
                    found.unwrap()
                };
                let request = find(2).await;
                let heard = client.subscribe(&find(3).await, false).await.unwrap();
                let mut app = App {
                    client: &client,
                    link: &link,
                    request,
                    heard,
                    replies: Joiner::new(),
                    sealing: Sealing::new(),
                    number: 1,
                    last: Vec::new(),
                };
                work(&mut app).await;
                app.sealing.end();
            };
            let is_whole = matches!(select(client.task(), talk).await, Either::Second(()));
            if is_whole && link.is_connected() {
                link.disconnect();
                while !matches!(link.next().await, ConnectionEvent::Disconnected { .. }) {}
            }
            is_whole
        };
        match select(runner.run(), all).await {
            Either::First(_) => panic!("the host of the phone has stopped"),
            Either::Second(is_whole) => is_whole,
        }
    }

    /// The same, and then the door has time to hear of the end too.
    async fn meets(&mut self, work: impl AsyncFnOnce(&mut App<'_, '_>)) {
        assert!(self.meet(work).await, "the device has ended the connection");
        LEFT.wait().await;
        Timer::after_millis(500).await;
    }

    pub async fn goes_in_the_middle_of_the_calculation(&mut self) {
        self.key = None;
        self.meets(async |app| {
            app.begin(&WELCOME).await;
            app.sends_share().await;
            // One of three pieces is done, or the device is in the middle of it.
            Timer::after_millis(10).await;
            let found = left("in the calculation");
            check(
                "the search finds secrets during the calculation",
                found.others > 0,
            );
        })
        .await;
    }

    pub async fn goes_before_proved(&mut self) {
        self.key = None;
        self.meets(async |app| {
            app.begin(&WELCOME).await;
            app.sends_share().await;
            app.takes_share().await;
            app.ask(PROVE, &with_length(&CONFIRM)).await;
        })
        .await;
    }

    /// With the label code. Meanwhile, others go on.
    pub async fn pairs(&mut self) {
        self.key = None;
        self.meets(async |app| {
            app.begin(&WELCOME).await;
            WATCHES.store(true, Relaxed);
            let start = Instant::now();
            app.sends_share().await;
            let answers = app.waits_and_asks().await;
            WATCHES.store(false, Relaxed);
            let calculated = start.elapsed().as_millis();
            let waited = LONGEST_WAIT.load(Relaxed);
            println!("the share of the device came after {calculated} ms");
            println!("meanwhile, a question took {answers} us at most, and a thread between waited {waited} us");
            check("the same phone gets its answers meanwhile", answers < 50_000);
            // One step of the door is more than ten times as long. A board needed 18 ms, and 21 ms after this program got more
            // tests. The emulator counts the same instructions for both. Why the board is slower is not known.
            check("other threads go on meanwhile", waited < 30_000);

            app.last_part(&CONFIRM, 0).await;
            let found = left("while the phone is connected");
            let is_right = found.others == 0 && found.in_aes == [true, false];
            check("only the keys in AES are there", is_right);
            app.knows_the_device().await;
        })
        .await;
    }

    pub async fn comes_back(&mut self) {
        self.meets(async |app| {
            app.begin(&KNOWN_WELCOME).await;
            let start = Instant::now();
            app.ask(PROVE, &with_length(&FIRST)).await;
            let answer = app.message().await;
            check(
                "the device shows the key of the phone",
                is_part(&answer, &CONTINUE),
            );
            app.last_part(&SECOND, 1).await;
            println!(
                "a known phone is in after {} ms",
                start.elapsed().as_millis()
            );
            let found = left("while the known phone is connected");
            let is_right = found.others == 0 && found.in_aes == [false, true];
            check("only the later keys in AES are there", is_right);
            app.knows_the_device().await;
        })
        .await;
    }
}

fn with_length(proof: &[u8]) -> Vec<u8, 116> {
    let length = (proof.len() as u16).to_le_bytes();
    length.iter().chain(proof).copied().collect()
}

/// Whether the message is `Continue` with this part of a proof.
fn is_part(message: &[u8], proof: &[u8]) -> bool {
    message[..2] == [1, 0x81] && message[4..] == with_length(proof)[..]
}

impl App<'_, '_> {
    pub async fn says_hello(&mut self) {
        self.send(&HELLO).await;
        assert_eq!(self.message().await[..], KNOWN_WELCOME);
    }

    pub async fn proves_part(&mut self, proof: &[u8]) {
        self.ask(PROVE, &with_length(proof)).await;
    }

    /// The rest of the proof. Then everything is sealed.
    pub async fn is_owner(&mut self, proof: &mut Proof) {
        let answer = self.message().await;
        // Behind the header and the length.
        let second = proof.second(&answer[6..]);
        self.proves_part(&second).await;
        proof.starts(&mut self.sealing);
        self.replies.only_sealed();
        let message = self.message().await;
        assert_eq!((&message[..2], message[4]), (&PROVED[..], 2));
    }

    /// Takes one message: an answer that nobody looks at, a record of the state, or that this was all.
    pub async fn hears(&mut self, kept: &mut Kept) {
        let message = self.message().await;
        let number = |at: usize| u32::from_le_bytes(message[at..at + 4].try_into().unwrap());
        match message[..2] {
            [0x41, 0x81] => {
                kept.light = Some([message[8], message[9]]);
                if kept.is_whole {
                    kept.revision = number(4);
                }
            }
            [2, 0x81] => {
                (kept.start, kept.revision) = (number(4), number(8));
                kept.is_whole = true;
            }
            [3, 0x83] | [0x40, 0x81] => {}
            _ => panic!("{:?}", &message[..]),
        }
    }

    /// Asks, and gives the frame that went over the air.
    pub async fn ask_and_keep(&mut self, what: [u8; 2], fields: &[u8]) -> Vec<u8, 64> {
        self.ask(what, fields).await;
        self.last.clone()
    }

    /// Sends an old frame once more, and waits until the device ends the connection for that.
    pub async fn replay(&mut self, old: &[u8]) {
        // The end can come before the answer.
        let _ = self.client.write_characteristic(&self.request, old).await;
        let start = Instant::now();
        while self.link.is_connected() {
            assert!(
                start.elapsed().as_secs() < 3,
                "the device took an old command"
            );
            Timer::after_millis(1).await;
        }
    }

    async fn begin(&mut self, welcome: &[u8]) {
        assert_eq!(HELLO[6..8], messages::VERSION);
        self.send(&HELLO).await;
        let message = self.message().await;
        check("the device says Welcome", message[..] == *welcome);
    }

    async fn sends_share(&mut self) {
        self.ask(PROVE, &with_length(&[0])).await;
        assert!(self.message().await.starts_with(&[1, 0x81]));
        self.ask(PROVE, &with_length(&SHARE)).await;
    }

    async fn takes_share(&mut self) {
        let answer = self.message().await;
        check("the device knows the label code", is_part(&answer, &ANSWER));
        // From here on the app could store it with the key of the phone.
        check("the same message has its ID", answer.ends_with(&DEVICE));
    }

    /// Asks other things until the share of the device comes. Gives the longest time of a question in microseconds.
    async fn waits_and_asks(&mut self) -> u32 {
        let (mut longest, mut questions) = (0, 0);
        loop {
            let start = Instant::now();
            self.ask(DEVICE_INFORMATION, &[]).await;
            let mut message = self.message().await;
            let is_share = is_part(&message, &ANSWER);
            if is_share {
                message = self.message().await;
            }
            assert_eq!(message[4], Reason::NotProved as u8);
            if is_share {
                println!("{} questions in the calculation", questions);
                return longest;
            }
            longest = longest.max(start.elapsed().as_micros() as u32);
            questions += 1;
            Timer::after_millis(5).await;
        }
    }

    async fn last_part(&mut self, proof: &[u8], pair: usize) {
        self.ask(PROVE, &with_length(proof)).await;
        secrets::start(&mut self.sealing, Side::App, pair);
        self.replies.only_sealed();
        let message = self.message().await;
        let [low, high] = self.number.to_le_bytes();
        let proved = [PROVED[0], PROVED[1], low, high, 2];
        check(
            "the phone is the owner, in a sealed message",
            message[..] == proved,
        );
    }

    async fn knows_the_device(&mut self) {
        self.ask(DEVICE_INFORMATION, &[]).await;
        let message = self.message().await;
        let is_right = message[..2] == [1, 0x83] && message[4..20] == DEVICE;
        check("the phone gets the ID of the device, sealed", is_right);
    }

    pub async fn ask(&mut self, what: [u8; 2], fields: &[u8]) {
        self.number += 1;
        let mut message: Vec<u8, 104> = Vec::from_slice(&what).unwrap();
        message
            .extend_from_slice(&self.number.to_le_bytes())
            .unwrap();
        message.extend_from_slice(fields).unwrap();
        self.send(&message).await;
    }

    async fn send(&mut self, message: &[u8]) {
        let mut out = [0; SEALED_MAX];
        let mut frames = match self.sealing.is_ended() {
            true => Frames::new(message, 244),
            false => {
                let sealed = self.sealing.seal(On::Request, message, &mut out).unwrap();
                Frames::sealed(sealed, 244)
            }
        }
        .unwrap();
        while let Some(frame) = frames.next(&mut [0; MAX_FRAME]) {
            self.last = Vec::from_slice(frame).unwrap_or_default();
            let written = self.client.write_characteristic(&self.request, frame).await;
            written.unwrap();
        }
    }

    pub async fn message(&mut self) -> Vec<u8, 160> {
        loop {
            let gone = async {
                while self.link.is_connected() {
                    Timer::after(Duration::from_millis(100)).await;
                }
            };
            let Either::First(frame) = select(self.heard.next(), gone).await else {
                panic!("the device has ended the connection");
            };
            if self.replies.put(frame.as_ref(), 0).unwrap().is_none() {
                continue;
            }
            let message = self.replies.message_mut().unwrap();
            let message = match self.sealing.is_ended() {
                true => message,
                false => self.sealing.open(On::Reply, message).unwrap(),
            };
            return Vec::from_slice(message).unwrap();
        }
    }
}
