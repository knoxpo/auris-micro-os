//! A device and a phone on one chip, up to the first sealed messages. It measures the stack of both threads of the
//! device, how long others wait while the device calculates, and which secrets stay in memory.
//!
//! The device is a program as in the `connect` example: Bluetooth in one thread, and the door in a less urgent one.
//! The phone is a second Bluetooth host in a thread of its own. There is no radio: the packets go from one to the
//! other in memory. So this also runs in the emulator. The flash is simulated in RAM, and the messages of the phone
//! and all random numbers of the proofs are fixed, from `label_code.txt` and `known_phone.txt` in
//! `crates/pairing/tests`. So it changes nothing on a board.
//!
//! `scripts/emulator.sh connect-test 300 "connect-test: "`
#![no_std]
#![no_main]

extern crate alloc;

#[allow(dead_code, reason = "shared with the tests of the auris package")]
#[path = "../../../../crates/auris/tests/hosts/air.rs"]
mod air;
mod memory;
/// Made by `auris-schema` from the file beside it. A product has a file of its own.
#[rustfmt::skip]
#[allow(dead_code)]
#[path = "../../../../crates/protocol/tests/lamp/messages.rs"]
mod messages;
mod app;
mod secrets;
mod values;

use alloc::boxed::Box;
use core::{
    ptr::null_mut,
    sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::*},
};

use air::{Air, Controller};
use auris::{
    Duration, MAX_THREADS, ThreadCx,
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
    embassy_time::{Instant, Timer},
    info, println,
};
use auris_storage::Storage;
use secrets::NOTHING;

#[bluetooth::device(name = "Lamp", connections = 2, remember)]
struct Lamp {
    connect: Connect,
}

static DESK: Desk = Desk::new();
static BUTTON: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static RESET: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// For the thread of the phone, once it is there.
static AIR: AtomicPtr<Air> = AtomicPtr::new(null_mut());

/// The same as in the `connect` example.
const STACK: usize = 28672;
const DOOR_STACK: usize = 16384;

#[auris::main(priority = 10, stack = STACK, threads = [phone, door, other])]
fn main(cx: ThreadCx) -> ! {
    // `Air` is only made for one thread. Here a thread that is more urgent than the other uses it too. It
    // can interrupt the other one at any place, but always finishes first, as a call from there would. If
    // that happens while a list is in use, its `RefCell` panics.
    let air = Box::leak(Box::new(Air::default()));
    AIR.store(air, Release);
    let bluetooth = Bluetooth::new(Controller { air, me: 0 });
    auris::run_tasks(&cx, |spawner| spawner.spawn(lamp(bluetooth).unwrap()))
}

#[auris::task]
async fn lamp(bluetooth: Bluetooth<Controller<'static>>) {
    let ended = Lamp::run(bluetooth, async |device| {
        DESK.ready(device).await;
        let phones = join(serve(device), serve(device));
        join(phones, DESK.keep(device)).await;
    })
    .await;
    panic!("Bluetooth has stopped: {ended:?}");
}

async fn serve(device: &Device<'_, Lamp, Controller<'static>>) {
    while let Ok(phone) = device.advertise().await {
        let mut session = device.connect.session(phone, messages::VERSION, &DESK);
        loop {
            match session.next().await {
                Next::Message => {
                    let ticket = match session.receive::<messages::Command>(|_| None) {
                        None => continue,
                        Some(Auris(ticket, Request::GetDevice(_))) => {
                            let about = About {
                                id: values::DEVICE,
                                product: "lamp",
                                name: &DESK.name(),
                                firmware: [0, 0, 1],
                            };
                            let written = session.write(|connection, out| {
                                connection.reply(ticket, &about, out).map(Some)
                            });
                            assert!(written.unwrap());
                            continue;
                        }
                        Some(Auris(ticket, _) | Product(ticket, _)) => ticket,
                    };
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

#[auris::thread(priority = 3, stack = DOOR_STACK)]
fn door(cx: ThreadCx) -> ! {
    auris::run_tasks(&cx, |spawner| spawner.spawn(who_may_come_in().unwrap()))
}

/// The longest piece of work of the door, in microseconds.
static LONGEST_STEP: AtomicU32 = AtomicU32::new(0);

#[auris::task]
async fn who_may_come_in() {
    let mut flash = memory::Simulated::empty();
    let mut storage = Storage::open(&mut flash, &memory::LAYOUT).unwrap();
    let device = DeviceId::from_random(values::DEVICE).unwrap();
    let record = CodeRecord::new(&values::RECORD).unwrap();
    let door = Door::open(&DESK, &mut storage, &mut flash, device, record, |_, _| {
        Ok(())
    });
    let mut door = door.unwrap();
    loop {
        match select3(door.wait(), BUTTON.wait(), RESET.wait()).await {
            Either3::First(()) => {}
            Either3::Second(()) => door.button(),
            Either3::Third(()) => door
                .reset(&mut storage, &mut flash, |_, _| Ok(()))
                .await
                .unwrap(),
        }
        let start = Instant::now();
        let news = door.step(&mut storage, &mut flash, values::random);
        // At other times, the search for secrets interrupts it.
        if WATCHES.load(Relaxed) {
            LONGEST_STEP.fetch_max(start.elapsed().as_micros() as u32, Relaxed);
        }
        if let Some(news) = news {
            println!("the door: {news:?}");
        }
    }
}

#[auris::thread(priority = 5, stack = 20480)]
fn phone(cx: ThreadCx) -> ! {
    // SAFETY: `main` is more urgent, so it has stored the address before this thread runs. See there.
    let air = unsafe { &*AIR.load(Acquire) };
    auris::run_tasks(&cx, |spawner| spawner.spawn(test(air).unwrap()))
}

/// The longest time that a thread between the door and Bluetooth had to wait, in microseconds, while `WATCHES`.
static LONGEST_WAIT: AtomicU32 = AtomicU32::new(0);
static WATCHES: AtomicBool = AtomicBool::new(false);

/// Stands for all other threads of a product, and for the one that feeds the watchdog.
#[auris::thread(priority = 4, stack = 2048)]
fn other(cx: ThreadCx) -> ! {
    const PAUSE: u32 = 1_000;
    loop {
        let start = Instant::now();
        let watched = WATCHES.load(Relaxed);
        cx.sleep(Duration::from_micros(PAUSE.into()));
        if watched && WATCHES.load(Relaxed) {
            let waited = start.elapsed().as_micros() as u32 - PAUSE;
            LONGEST_WAIT.fetch_max(waited, Relaxed);
        }
    }
}

static FAILED: AtomicU32 = AtomicU32::new(0);

fn check(name: &str, is_right: bool) {
    println!("{} {name}", if is_right { "pass" } else { "FAIL" });
    FAILED.fetch_add(u32::from(!is_right), Relaxed);
}

/// Shows which of the secrets are in memory now.
fn left(when: &str) -> secrets::Found {
    secrets::search(when, memory::place())
}

#[auris::task]
async fn test(air: &'static Air) {
    let mut phone = app::Phone::new(air);
    secrets::prepare();
    let found = left("at the start");
    check("no secret is there at the start", found == NOTHING);
    phone.goes_in_the_middle_of_the_calculation().await;
    let found = left("after the phone went in the calculation");
    check(
        "nothing is left after the phone went in the calculation",
        found == NOTHING,
    );
    phone.goes_before_proved().await;
    let found = left("after the phone went before `Proved`");
    check(
        "nothing is left after the phone went before `Proved`",
        found == NOTHING,
    );

    RESET.signal(());
    Timer::after_millis(500).await;
    phone.pairs().await;
    let found = left("after the end of the connection");
    check("nothing is left after a pairing", found == NOTHING);
    phone.comes_back().await;
    let found = left("after a known phone has gone");
    check("nothing is left after a known phone", found == NOTHING);

    // The device knows its Bluetooth key until somebody removes it. The desk only passes it on.
    let key = phone.bluetooth_key();
    let all = key.places(secrets::RAM);
    check("the search finds the Bluetooth key of the phone", all > 0);
    let desk = &raw const DESK as usize;
    let desk = desk..desk + size_of::<Desk>();
    check(
        "the desk has passed on the Bluetooth key and does not keep it",
        key.places(desk.clone()) == 0,
    );
    RESET.signal(());
    Timer::after_millis(500).await;
    check(
        "nor has it the key of a removed phone",
        key.places(desk) == 0,
    );
    // The host, the stacks and the simulated phone itself. Nothing clears those.
    println!(
        "the whole RAM has that key in {all} places, and in {} after the removal",
        key.places(secrets::RAM)
    );

    for thread in (0..MAX_THREADS).filter_map(info) {
        let name = thread.name;
        println!("stack of {name}: {} bytes used", thread.stack_used);
        let limit = match name {
            "main" => STACK,
            "door" => DOOR_STACK,
            _ => continue,
        };
        // Room for the registers of an interrupted thread, and for a change of the compiler.
        check(
            "a tenth of its stack is free",
            thread.stack_used < limit * 9 / 10,
        );
    }
    println!(
        "{} bytes for the desk, {} for the door",
        size_of::<Desk>(),
        size_of::<Door>()
    );
    println!(
        "the longest step of the door took {} us",
        LONGEST_STEP.load(Relaxed)
    );
    println!(
        "connect-test: {}",
        if FAILED.load(Relaxed) == 0 {
            "ok"
        } else {
            "FAILED"
        }
    );
}
