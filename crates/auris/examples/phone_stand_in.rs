//! Stands in for the bridge of `tools/phone` **and** for the ESP32, so that everything but the radio can be tested. It
//! speaks the same lines as the bridge. The device is that of `examples/esp32/connect`, with its public label, on a
//! simulated kernel. The Bluetooth host is the real one on both sides, and the radio, the flash and the time are not.
//!
//! `phone_stand_in <line> <damage>` damages one of its lines, counted from 0. See [`Damage`].
//! `phone_stand_in pressed` presses its button before each connection. Then `auris-phone` can ask `mac_phone.py` for it,
//! as with a real board.
//!
//! `phone_stand_in two <socket>` has a second phone, for a second bridge at that socket. Then the simulated time goes on
//! with the real one, because neither bridge may hold up the other.
//!
//! At its start, the device has an owner and a name, which the factory reset has to remove. The owner has the address of
//! the phone that comes, and other Bluetooth keys: somebody has removed the lamp in the settings of the phone.
//! `phone_stand_in keeps-all` says that the reset is done and does nothing, and `phone_stand_in keeps-name` removes only
//! the owner. Only with `pressed` the device knows nobody, because nobody tells it to reset then.

use std::{
    io::{Read, Write, stdin, stdout},
    os::unix::net::UnixStream,
    process::exit,
    sync::mpsc::{Receiver, TryRecvError, channel},
};

use auris::{
    bluetooth::{self, Bluetooth, Device},
    connect::{
        Asked::{Auris, Product},
        CodeRecord, Connect, Desk, DeviceId, Door, Next, Shared,
        protocol::{
            Leases,
            auris::{Device as About, Reason, Request},
            limits,
        },
    },
    embassy_futures::{
        join::{join, join3},
        select::{Either3, select, select3},
    },
    embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal},
    embassy_time::Timer,
};
use auris_pairing::{PHONES, Role, read_phones, set_name};
use auris_phone::{
    Link, Value,
    lines::{Lines, Order, Said},
};
use auris_storage::{Key, Owner, SYSTEM_OWNERS, Storage};

#[path = "../../../examples/esp32/connect/src/label.rs"]
#[allow(dead_code)]
mod label;
#[rustfmt::skip]
#[allow(dead_code)]
#[path = "../../protocol/tests/lamp/messages.rs"]
mod messages;
use messages::{Command, Light, Mode, SetLight, SetLightReply};
#[path = "../tests/secured/world.rs"]
#[allow(dead_code, reason = "shared with the tests")]
mod world;

use world::{
    aes,
    air::{Air, Controller},
    device::{Disk, LAYOUT, air},
    phone::{REPLY, Radio, User},
};

/// How many phones the device serves at once.
const CONNECTIONS: usize = 2;

#[bluetooth::device(name = "Lamp", connections = crate::CONNECTIONS, remember)]
struct Lamp {
    connect: Connect,
}

type LampDevice<'d> = Device<'d, Lamp, Controller<'static>>;
type Wake = Signal<CriticalSectionRawMutex, ()>;

static DESK: Desk = Desk::new();

/// What both phones see, and which one may steer.
type Now = Shared<messages::State, { messages::LEASES.len() }>;
const OFF: Light = Light {
    mode: Mode::Off,
    level: 0,
};

static PRESSED: Wake = Signal::new();
static HELD: Wake = Signal::new();
static BUTTON_DONE: Wake = Signal::new();

fn main() {
    world::run_with(both, who_may_come_in);
}

#[auris::task]
async fn both() {
    let air = air();
    let ended = Lamp::run(
        Bluetooth::new(air.controller(0)),
        async |device: &LampDevice<'_>| {
            DESK.ready(device).await;
            // A stand-in needs no other number at each start.
            let state = messages::State::new(1);
            let now = Now::new(state, Leases::new(messages::LEASES, limits::LEASE_MS));
            now.set(&OFF).unwrap();
            let phones = join(serve(device, &now), serve(device, &now));
            let device = join3(phones, no_light_without_a_lease(&now), DESK.keep(device));
            let phones = async {
                if mode() != "two" {
                    return bridge(air, 1, Out::new(Box::new(stdout())), Orders::default()).await;
                }
                let path = std::env::args().nth(2).expect("two needs a socket");
                let second = UnixStream::connect(path).unwrap();
                let orders = Orders::meanwhile(second.try_clone().unwrap());
                let second = bridge(air, 2, Out::new(Box::new(second)), orders);
                let first = Out::new(Box::new(stdout()));
                let first = bridge(air, 1, first, Orders::meanwhile(stdin()));
                join(Box::pin(first), Box::pin(second)).await;
            };
            select(Box::pin(device), Box::pin(phones)).await;
        },
    );
    Box::pin(ended).await.expect("the host has ended");
}

/// These two are as in the example, but without its prints.
async fn no_light_without_a_lease(now: &Now) {
    loop {
        // The light is all that a lease controls here.
        let _ = now.lease_ended().await;
        now.set(&OFF).unwrap();
    }
}

async fn serve(device: &LampDevice<'_>, now: &Now) {
    while let Ok(phone) = device.advertise().await {
        let mut session = device.connect.session(phone, messages::VERSION, &DESK);
        loop {
            match now.next(&mut session).await {
                Next::Message => match now.receive::<Command>(&mut session) {
                    None => {}
                    Some(Auris(ticket, Request::GetDevice(_))) => {
                        let about = About {
                            id: label::DEVICE,
                            product: "lamp",
                            name: &DESK.name(),
                            firmware: [0, 0, 1],
                        };
                        let written = session.write(|connection, out| {
                            connection.reply(ticket, &about, out).map(Some)
                        });
                        assert!(written.unwrap());
                    }
                    Some(Product(ticket, Command::SetLight(SetLight { level, .. }))) => {
                        let mode = if level > 0 { Mode::Steady } else { Mode::Off };
                        now.set(&Light { mode, level }).unwrap();
                        let written = session.write(|connection, out| {
                            connection.reply(ticket, &SetLightReply, out).map(Some)
                        });
                        assert!(written.unwrap());
                    }
                    Some(Auris(ticket, _)) => {
                        if let Some(no) = session.connection().refuse(ticket, Reason::NotNow, 0) {
                            session.answer(&no);
                        }
                    }
                },
                Next::Ended(_) => break,
                Next::Sent | Next::Write(_) => {}
            }
        }
    }
}

fn mode() -> String {
    std::env::args().nth(1).unwrap_or_default()
}

/// Stores an owner and a name, as if they were from an earlier time.
fn remember_somebody(storage: &mut Storage, flash: &mut Disk) {
    // The role, the ID and the phone key. Then the Bluetooth keys: format, kind of address, address and two keys.
    let mut record = vec![Role::Owner as u8];
    record.extend([[3; 16], [4; 16], [5; 16]].concat());
    record.extend([1, 0]);
    record.extend(User::new(1).person.own);
    record.extend([[1; 16], [6; 16]].concat());
    let place = Key::pairing(Owner::new(SYSTEM_OWNERS + 2, 1), 1, record.len());
    storage.set(flash, &place, &record).unwrap();
    set_name(storage, flash, "an old name").unwrap();
    let mut phones = [const { None }; PHONES];
    read_phones(storage, flash, &mut phones).unwrap();
    let first = phones[0].as_ref().expect("the record has another form");
    assert_eq!(first.role, Role::Owner);
}

#[auris::task]
async fn who_may_come_in() {
    let mode = mode();
    let mut flash = Disk::new();
    let mut storage = Storage::open(&mut flash, &LAYOUT).unwrap();
    if mode != "pressed" {
        remember_somebody(&mut storage, &mut flash);
    }
    let device = DeviceId::from_random(label::DEVICE).unwrap();
    let record = CodeRecord::new(&label::RECORD).unwrap();
    let door = Door::open(&DESK, &mut storage, &mut flash, device, record, |_, _| {
        Ok(())
    });
    let mut door = door.unwrap();
    // A stand-in needs no good random numbers.
    let mut random = world::flash::Rng(1);
    loop {
        match select3(door.wait(), PRESSED.wait(), HELD.wait()).await {
            Either3::First(()) => {}
            Either3::Second(()) => {
                door.button();
                BUTTON_DONE.signal(());
            }
            Either3::Third(()) if mode == "keeps-all" => BUTTON_DONE.signal(()),
            Either3::Third(()) => {
                let reset = door.reset(&mut storage, &mut flash, |_, _| Ok(()));
                reset.await.unwrap();
                // The real device starts again here.
                if mode == "keeps-name" {
                    set_name(&mut storage, &mut flash, "an old name").unwrap();
                }
                let again = Door::open(&DESK, &mut storage, &mut flash, device, record, |_, _| {
                    Ok(())
                });
                door = again.unwrap();
                BUTTON_DONE.signal(());
            }
        }
        let fill = |to: &mut [u8]| {
            to.copy_from_slice(&random.bytes(to.len()));
            true
        };
        door.step(&mut storage, &mut flash, fill);
    }
}

/// What happens to one line.
#[derive(Clone, Copy, PartialEq)]
enum Damage {
    /// Its last character is missing.
    Short,
    /// Its last character is another one.
    Changed,
    /// It comes twice.
    Twice,
    /// It never comes, and nothing after it either.
    Cut,
    /// It never ends.
    Endless,
}

struct Out {
    to: Box<dyn Write>,
    number: usize,
    damage: Option<(usize, Damage)>,
    presses: bool,
}

impl Out {
    fn new(to: Box<dyn Write>) -> Self {
        let arguments: Vec<_> = std::env::args().skip(1).collect();
        let damage = match &arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            [] | ["pressed" | "keeps-all" | "keeps-name"] | ["two", _] => None,
            [line, damage] => {
                let damage = match *damage {
                    "short" => Damage::Short,
                    "changed" => Damage::Changed,
                    "twice" => Damage::Twice,
                    "cut" => Damage::Cut,
                    "endless" => Damage::Endless,
                    other => panic!("no damage {other}"),
                };
                Some((line.parse().unwrap(), damage))
            }
            _ => {
                panic!(
                    "usage: phone_stand_in [pressed | keeps-all | keeps-name | two <socket> | <line> <damage>]"
                )
            }
        };
        Self {
            to,
            number: 0,
            damage,
            presses: mode() == "pressed",
        }
    }

    fn say(&mut self, said: &Said) {
        let mut line = said.line();
        let damage = self.damage.filter(|(number, _)| *number == self.number);
        self.number += 1;
        match damage {
            None => {}
            Some((_, Damage::Short)) => drop(line.pop()),
            Some((_, Damage::Changed)) => {
                let last = line.pop().unwrap();
                line.push(if last == '0' { '1' } else { '0' });
            }
            Some((_, Damage::Twice)) => line = format!("{line}\n{line}"),
            Some((_, Damage::Cut)) => {
                self.write(&line.as_bytes()[..line.len() / 2]);
                exit(0)
            }
            Some((_, Damage::Endless)) => {
                self.write(&line.as_bytes().repeat(2_000 / line.len() + 1));
                return;
            }
        }
        self.write((line + "\n").as_bytes());
    }

    /// In small pieces, as a pipe may give them.
    fn write(&mut self, mut bytes: &[u8]) {
        for size in (1..=7).cycle() {
            if bytes.is_empty() {
                return;
            }
            let (piece, rest) = bytes.split_at(size.min(bytes.len()));
            // The other side stops at the first damage.
            if self.to.write_all(piece).is_err() || self.to.flush().is_err() {
                exit(1);
            }
            bytes = rest;
        }
    }
}

#[derive(Default)]
struct Orders {
    lines: Lines,
    /// What another thread reads. Without it, `next` reads and waits itself.
    meanwhile: Option<Receiver<Vec<u8>>>,
}

impl Orders {
    fn meanwhile(mut from: impl Read + Send + 'static) -> Self {
        let (sender, heard) = channel();
        std::thread::spawn(move || {
            let mut some = [0; 4096];
            while let Ok(length @ 1..) = from.read(&mut some) {
                if sender.send(some[..length].into()).is_err() {
                    return;
                }
            }
        });
        Self {
            lines: Lines::default(),
            meanwhile: Some(heard),
        }
    }

    /// The next order. With one bridge, the simulated time stands still until it is here.
    async fn next(&mut self) -> Order {
        loop {
            if let Some(line) = self.lines.next_line().expect("a damaged order") {
                return Order::read(&line).expect("a wrong order");
            }
            let bytes = match &self.meanwhile {
                None => {
                    let mut some = [0; 5];
                    let length = stdin().read(&mut some).unwrap();
                    some[..length].into()
                }
                Some(heard) => match heard.try_recv() {
                    Ok(bytes) => bytes,
                    Err(TryRecvError::Disconnected) => vec![],
                    Err(TryRecvError::Empty) => {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                        Timer::after_millis(1).await;
                        continue;
                    }
                },
            };
            if bytes.is_empty() {
                self.lines.end().expect("half an order");
                exit(0)
            }
            self.lines.put(&bytes);
        }
    }
}

async fn bridge(air: &'static Air, side: usize, mut out: Out, mut orders: Orders) {
    let user = User::new(side as u8);
    out.say(&Said::Ready);
    loop {
        match orders.next().await {
            Order::Connect => {
                if out.presses {
                    press(&PRESSED).await;
                }
                let work = async |connection: &world::person::PhoneConnection<'_>| {
                    let radio = Radio::new(air, side);
                    Timer::after_millis(5).await;
                    radio.mtu(247).await.unwrap();
                    if !user.person.secure(connection).await {
                        return Said::Failed("no encryption".into());
                    }
                    radio.subscribe(REPLY, true).await.unwrap();
                    out.say(&Said::Connected(244));
                    carry(&radio, &mut out, &mut orders).await;
                    Said::Disconnected
                };
                let ended = user.person.meet(air, side, work).await;
                out.say(&ended);
            }
            Order::Press => button(&PRESSED, &mut out).await,
            Order::Hold => button(&HELD, &mut out).await,
            Order::Disconnect | Order::Write(_) => out.say(&Said::Disconnected),
            Order::Forget => {
                user.forget_bluetooth();
                out.say(&Said::Done);
            }
            Order::Ask(_) | Order::Keep(_) | Order::Kept | Order::Flight(_) => {
                panic!("an order for the app")
            }
        }
    }
}

async fn button(which: &Wake, out: &mut Out) {
    press(which).await;
    out.say(&Said::Done);
}

async fn press(which: &Wake) {
    which.signal(());
    BUTTON_DONE.wait().await;
    // Bluetooth hears of it a moment later.
    Timer::after_millis(1).await;
}

/// Until one side leaves.
async fn carry(radio: &Radio<'_>, out: &mut Out, orders: &mut Orders) {
    loop {
        match orders.next().await {
            Order::Write(frame) => {
                if radio.write(&frame).await.is_err() {
                    return;
                }
                out.say(&Said::Written);
                radio.patience_ms.set(3_000);
                while let Ok((Value::Reply, frame)) = radio.frame().await {
                    out.say(&Said::Reply(frame));
                    // More frames of it follow at once.
                    radio.patience_ms.set(50);
                }
                if !radio.is_connected() {
                    return;
                }
            }
            Order::Press => button(&PRESSED, out).await,
            Order::Disconnect => return,
            _ => panic!("an order at the wrong time"),
        }
    }
}
