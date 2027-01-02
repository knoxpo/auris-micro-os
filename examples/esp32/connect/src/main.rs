//! A lamp that pairs with two phones, and then talks with them in the sealed messages of Auris Connect.
//!
//! **No outside expert has reviewed the pairing or the sealing.** An iPhone and an Android phone have used it with test
//! apps, on one ESP32. Much of its code also runs in the tests on a computer and in the emulator, with simulated phones.
//!
//! `scripts/run.sh connect 600`, and then:
//!
//! 1. Press the button BOOT. A new phone can pair for 60 seconds.
//! 2. Connect with an app that knows Auris Connect, and give it the code `K7RM-4XPC`. The first phone is the owner.
//! 3. Hold BOOT for 10 seconds. That removes all phones, and restarts the device.
//!
//! Both phones see the state of the light. One of them at a time may change it, while it holds the lease for that. When
//! the lease ends, for example because the connection breaks, the light goes off.
//!
//! **Only for a test: the label code is public**, and the flash is not encrypted. The lamp has no light: it prints what
//! the light would do.
#![no_std]
#![no_main]

use auris::{
    ThreadCx,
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
        select::{Either, Either3, select, select3},
    },
    embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal},
    embassy_time::{Duration, Ticker},
    println,
    wiring::{Button, ButtonEvent},
};
use auris_chip_esp32::{flash::RomFlash, layout::MICRO, random, watchdog};
use auris_kernel_esp32::flash::WindowedFlash;
use auris_storage::{Layout, Storage};

mod label;
mod watch;
/// Made by `auris-schema` from the file beside it. A product has a file of its own.
#[rustfmt::skip]
#[allow(dead_code)]
#[path = "../../../../crates/protocol/tests/lamp/messages.rs"]
mod messages;
use messages::{Command, Light, Mode, SetLight, SetLightReply};

auris::board!();

#[bluetooth::device(name = "Lamp", connections = 2, remember)]
struct Lamp {
    connect: Connect,
}

/// Where the Bluetooth thread and the thread of the door meet.
static DESK: Desk = Desk::new();

/// What both phones see, and which one may steer.
type Now = Shared<messages::State, { messages::LEASES.len() }>;
const OFF: Light = Light {
    mode: Mode::Off,
    level: 0,
};

static PRESSED: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static HELD: Signal<CriticalSectionRawMutex, ()> = Signal::new();

#[auris::main(priority = 10, stack = 29696, threads = [door, button])]
fn main(cx: ThreadCx) -> ! {
    let bluetooth = match bluetooth::start(&cx) {
        Ok(bluetooth) => bluetooth,
        Err(error) => panic!("the radio did not start: {error:?}"),
    };
    auris::run_tasks(&cx, |spawner| spawner.spawn(lamp(bluetooth).unwrap()))
}

#[auris::task]
async fn lamp(bluetooth: Bluetooth) {
    let ended = Lamp::run(bluetooth, async |device| {
        // The door has the stored phones.
        DESK.ready(device).await;
        // A phone sees by this number that the device has started again.
        let mut start = [0; 4];
        random::fill(&mut start).expect("the radio is on");
        let state = messages::State::new(u32::from_le_bytes(start));
        let now = Now::new(state, Leases::new(messages::LEASES, limits::LEASE_MS));
        now.set(&OFF).expect("it is within the limits");
        // One for each phone.
        let phones = join(serve(device, &now), serve(device, &now));
        join3(phones, no_light_without_a_lease(&now), DESK.keep(device)).await;
    })
    .await;
    panic!("Bluetooth has stopped: {ended:?}");
}

/// Nobody steers any more, so the light goes off.
async fn no_light_without_a_lease(now: &Now) {
    loop {
        let end = now.lease_ended().await;
        // A real lamp switches its light off here, before anything else.
        now.set(&OFF).expect("it is within the limits");
        println!(
            "the light is off, because the lease has ended: {:?}",
            end.by
        );
    }
}

async fn serve(device: &Device<'_, Lamp>, now: &Now) {
    while let Ok(phone) = device.advertise().await {
        let mut session = device.connect.session(phone, messages::VERSION, &DESK);
        println!("connected");
        println!("memory of the radio: {:?}", bluetooth::heap_use());
        let mut watch = watch::Watch::new();
        let mut seconds = Ticker::every(Duration::from_secs(1));
        loop {
            let next = match select(now.next(&mut session), seconds.next()).await {
                Either::First(next) => next,
                Either::Second(()) => {
                    if let Some(phone) = session.phone() {
                        watch.second(phone).await;
                    }
                    continue;
                }
            };
            match next {
                Next::Message => {
                    // The door does the proofs, the name and the other phones. `now` answers what is about state and
                    // leases. What comes here is from a phone that has proved who it is, and that may ask for this.
                    // Right after `receive` there is room for one answer, so nothing has to be kept for later.
                    match now.receive::<Command>(&mut session) {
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
                            if let Err(error) = written {
                                println!("no answer: {error:?}");
                            }
                        }
                        // This phone holds the lease.
                        Some(Product(ticket, Command::SetLight(SetLight { level, .. }))) => {
                            let mode = if level > 0 { Mode::Steady } else { Mode::Off };
                            now.set(&Light { mode, level })
                                .expect("it is within the limits");
                            println!("the light is at {level}%");
                            let written = session.write(|connection, out| {
                                connection.reply(ticket, &SetLightReply, out).map(Some)
                            });
                            if let Err(error) = written {
                                println!("no answer: {error:?}");
                            }
                        }
                        Some(Auris(ticket, _)) => {
                            if let Some(no) = session.connection().refuse(ticket, Reason::NotNow, 0)
                            {
                                session.answer(&no);
                            }
                        }
                    }
                }
                Next::Ended(ended) => {
                    println!("the connection has ended: {ended:?}");
                    watch.end();
                    println!("memory of the radio: {:?}", bluetooth::heap_use());
                    break;
                }
                Next::Sent | Next::Write(_) => {}
            }
        }
    }
}

/// Calculates and writes to flash, so it is less urgent than Bluetooth.
#[auris::thread(priority = 3, stack = 16384)]
fn door(cx: ThreadCx) -> ! {
    auris::run_tasks(&cx, |spawner| spawner.spawn(who_may_come_in().unwrap()))
}

#[auris::task]
async fn who_may_come_in() {
    // SAFETY: a task always runs in a thread.
    let cx = unsafe { ThreadCx::new() };
    // SAFETY: every other user of flash goes through a `WindowedFlash` too.
    let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
    let settings = Layout::new(MICRO.settings, MICRO.boot.sector_size);
    let mut storage = Storage::open(&mut flash, &settings).expect("the settings cannot be read");
    let device = DeviceId::from_random(label::DEVICE).expect("it is not all zeros");
    let record = CodeRecord::new(&label::RECORD).expect("the record is right");
    // This lamp has no settings of its own that a factory reset has to clear.
    let door = Door::open(&DESK, &mut storage, &mut flash, device, record, |_, _| {
        Ok(())
    });
    let mut door = door.expect("the stored phones cannot be read");
    println!(
        "press BOOT to pair, and give the app the code {}",
        label::CODE
    );
    println!("hold BOOT for 10 seconds to remove all phones");
    loop {
        match select3(door.wait(), PRESSED.wait(), HELD.wait()).await {
            Either3::First(()) => {}
            Either3::Second(()) => {
                door.button();
                println!("a new phone can pair for 60 seconds");
            }
            Either3::Third(()) => {
                let done = door.reset(&mut storage, &mut flash, |_, _| Ok(())).await;
                println!("factory reset: {done:?}");
                watchdog::reset();
            }
        }
        let fill = |to: &mut [u8]| random::fill(to).is_ok();
        if let Some(news) = door.step(&mut storage, &mut flash, fill) {
            println!("{news:?}");
        }
    }
}

#[auris::thread(priority = 4, stack = 4096)]
fn button(cx: ThreadCx) -> ! {
    let board = board::Board::take().expect("only this thread takes the board");
    let mut boot = board.boot;
    loop {
        match boot.poll(&cx) {
            Some(ButtonEvent::Pressed) => PRESSED.signal(()),
            Some(ButtonEvent::LongPressed) => HELD.signal(()),
            Some(ButtonEvent::Released) | None => {}
        }
        cx.sleep(Button::POLL);
    }
}
