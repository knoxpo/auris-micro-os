//! A lamp that pairs with two phones, and then talks with them in the sealed messages of Auris Connect.
//!
//! **No phone and no board has tried this example. No outside expert has reviewed the pairing or the sealing.** The same
//! code runs in the tests on a computer and in the emulator, with simulated phones.
//!
//! `scripts/run.sh connect 600`, and then:
//!
//! 1. Press the button BOOT. A new phone can pair for 60 seconds.
//! 2. Connect with an app that knows Auris Connect, and give it the code `K7RM-4XPC`. The first phone is the owner.
//! 3. Hold BOOT for 10 seconds. That removes all phones, and restarts the device.
//!
//! **Only for a test: the label code is public**, and the flash is not encrypted. The lamp has no light: it answers who
//! it is, and refuses commands for the light with `NotNow`.
#![no_std]
#![no_main]

use auris::{
    ThreadCx,
    bluetooth::{self, Bluetooth, Device},
    connect::{
        Asked::{Auris, Product},
        CodeRecord, Connect, Desk, DeviceId, Door, Next,
        protocol::auris::{Device as About, Reason, Request},
    },
    embassy_futures::{
        join::join,
        select::{Either3, select3},
    },
    embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal},
    println,
    wiring::{Button, ButtonEvent},
};
use auris_chip_esp32::{flash::RomFlash, layout::MICRO, random, watchdog};
use auris_kernel_esp32::flash::WindowedFlash;
use auris_storage::{Layout, Storage};

mod label;
/// Made by `auris-schema` from the file beside it. A product has a file of its own.
#[rustfmt::skip]
#[allow(dead_code)]
#[path = "../../../../crates/protocol/tests/lamp/messages.rs"]
mod messages;

auris::board!();

#[bluetooth::device(name = "Lamp", connections = 2, remember)]
struct Lamp {
    connect: Connect,
}

/// Where the Bluetooth thread and the thread of the door meet.
static DESK: Desk = Desk::new();
static PRESSED: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static HELD: Signal<CriticalSectionRawMutex, ()> = Signal::new();

#[auris::main(priority = 10, stack = 28672, threads = [door, button])]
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
        // One for each phone.
        let phones = join(serve(device), serve(device));
        join(phones, DESK.keep(device)).await;
    })
    .await;
    panic!("Bluetooth has stopped: {ended:?}");
}

async fn serve(device: &Device<'_, Lamp>) {
    while let Ok(phone) = device.advertise().await {
        let mut session = device.connect.session(phone, messages::VERSION, &DESK);
        println!("connected");
        loop {
            match session.next().await {
                Next::Message => {
                    // Proofs, the name and the other phones are done by the door. What comes here is from a phone that
                    // has proved who it is, and that may ask for this. Right after `receive` there is room for one
                    // answer, so nothing has to be kept for later.
                    let ticket = match session.receive::<messages::Command>(|_| None) {
                        None => continue,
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
                            continue;
                        }
                        Some(Auris(ticket, _) | Product(ticket, _)) => ticket,
                    };
                    // A real lamp does here what the phone asks for.
                    if let Some(no) = session.connection().refuse(ticket, Reason::NotNow, 0) {
                        session.answer(&no);
                    }
                }
                Next::Ended(ended) => {
                    println!("the connection has ended: {ended:?}");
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
