//! A lamp that talks with two phones in the messages of Auris Connect.
//!
//! **No phone can do anything but say Hello yet.** The check of the label code is in `crates/pairing`, but
//! the messages do not pass the proof on to it yet, and no outside expert has reviewed it. So every request is refused, and the device ends every connection after at most 95 seconds. No phone and no board
//! has tried this example.
//!
//! Only an example, not how a product should pair: anyone near can pair at any time.
#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use auris::{
    ThreadCx,
    bluetooth::{self, Bluetooth, Device},
    connect::{Connect, Next, protocol::auris::Reason},
    embassy_futures::join::join,
    embassy_time::Instant,
    println,
};

/// Made by `auris-schema` from the file beside it. A product has a file of its own.
#[rustfmt::skip]
#[allow(dead_code)]
#[path = "../../../../crates/protocol/tests/lamp/messages.rs"]
mod messages;

#[bluetooth::device(name = "Lamp", connections = 2)]
struct Lamp {
    connect: Connect,
}

#[auris::main(priority = 10, stack = 28672)]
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
        device.allow_pairing_until(Instant::MAX);
        // One for each phone.
        join(serve(device), serve(device)).await;
    })
    .await;
    panic!("Bluetooth has stopped: {ended:?}");
}

async fn serve(device: &Device<'_, Lamp>) {
    while let Ok(phone) = device.advertise().await {
        let mut session = device.connect.session(phone, messages::VERSION);
        println!("connected");
        loop {
            match session.next().await {
                Next::Message => {
                    use auris::connect::Asked::{Auris, Product};
                    // Hello is answered in here, and everything else refused, because no phone has a proof.
                    let ticket = match session.receive::<messages::Command>(|_| None) {
                        None => continue,
                        Some(Auris(ticket, _) | Product(ticket, _)) => ticket,
                    };
                    // Later, the lamp does here what the phone asks for.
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
