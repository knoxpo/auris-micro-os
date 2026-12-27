//! A device named "Auris" that a phone can see, connect to and pair with. The Bluetooth host is
//! TrouBLE. It runs in async tasks inside one thread of the kernel.
//!
//! The phone needs an app that shows Bluetooth LE services, such as nRF Connect. Reading the only
//! characteristic makes the phone pair, because it is only given out over an encrypted link.
//! After subscribing to it, the phone gets the number of seconds since the start, every second.
//!
//! Counts connection time, lost connections and memory, and prints them every minute. After one
//! connection has lasted an hour, it prints "bluetooth: ok".
//!
//! Only an example, not how a product should pair:
//! - Anyone near can pair at any time. Nothing proves who it is, since the board has no screen.
//! - Keys are not stored, so the phone pairs again on each connection.
#![no_std]
#![no_main]

use core::cell::Cell;

use auris::{MAX_THREADS, Priority, Stack, Thread, ThreadCx, info, println};
use auris_bluetooth::Hci;
use auris_chip_esp32::flash::RomFlash;
use auris_kernel_esp32::flash::WindowedFlash;
use auris_radio_esp32::{Radio, callbacks, heap_use};
use bt_hci::{cmd::info::ReadLocalVersionInformation, param::Status};
use embassy_futures::{join::join4, select::select};
use embassy_time::{Duration, Instant, Ticker};
use static_cell::StaticCell;
use trouble_host::prelude::*;

static STACK: Stack<16384> = Stack::new();
static MAIN: Thread = Thread::new("main", Priority::new(10), &STACK, main);
auris::app!(MAIN);

const NAME: &str = "Auris";
/// How long one connection has to last.
const GOAL: Duration = Duration::from_secs(3600);

#[gatt_server(connections_max = 1)]
struct Server {
    test: TestService,
}

#[gatt_service(uuid = "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20")]
struct TestService {
    /// Seconds since the start.
    #[characteristic(
        uuid = "6b2f0001-7f0a-4c39-9d3c-1f6a3d1c5e20",
        read,
        notify,
        permissions(encrypted)
    )]
    seconds: u32,
}

fn main(cx: ThreadCx) -> ! {
    static HCI: StaticCell<Hci<Radio>> = StaticCell::new();
    let before = cx.now();
    // SAFETY: nothing else in this program uses flash commands.
    let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
    let (radio, calibration) = match Radio::start(&cx, &mut flash) {
        Ok(started) => started,
        Err(error) => panic!("the radio did not start: {error:?}"),
    };
    let took = (cx.now() - before).as_micros() / 1000;
    println!("the controller runs after {took} ms, calibration: {calibration:?}");
    let hci = &*HCI.init(Hci::new(radio));
    auris_async::run(&cx, |spawner| spawner.spawn(bluetooth(hci).unwrap()))
}

/// What the test of an hour is about.
#[derive(Default)]
struct Counts {
    connections: Cell<u32>,
    /// Ended by neither the phone nor us, for example because the phone was too far away.
    lost: Cell<u32>,
    paired: Cell<u32>,
    pairing_failed: Cell<u32>,
    notified: Cell<u32>,
    since: Cell<Option<Instant>>,
    /// Of the connections that have ended.
    total: Cell<Duration>,
    longest: Cell<Duration>,
}

fn add_one(count: &Cell<u32>) {
    count.update(|count| count + 1);
}

#[embassy_executor::task]
async fn bluetooth(hci: &'static Hci<Radio>) {
    let mut resources: HostResources<_, DefaultPacketPool, 1, 2> = HostResources::new();
    // Uses the address from the factory, which phones accept like any other.
    let stack = trouble_host::new(ExternalController::<_, 1>::new(hci), &mut resources).build();
    let mut runner = stack.runner();
    let mut peripheral = stack.peripheral();
    let appearance = &appearance::UNKNOWN;
    let server = Server::new_with_config(GapConfig::Peripheral(PeripheralConfig {
        name: NAME,
        appearance,
    }))
    .unwrap();
    let counts = Counts::default();

    let host = async {
        let result = runner.run().await;
        panic!("the Bluetooth host has stopped: {result:?}");
    };
    let version = async {
        // Waits until the host has reset the controller.
        match stack.command(ReadLocalVersionInformation::new()).await {
            Ok(version) => println!("the host has reset the controller. Its version: {version:?}"),
            Err(error) => panic!("the controller did not tell its version: {error:?}"),
        }
    };
    let serve = async {
        loop {
            let connection = match advertise(&mut peripheral, &server).await {
                Ok(connection) => connection,
                Err(error) => panic!("no connection: {error:?}"),
            };
            use_connection(&connection, &server, &counts).await;
        }
    };
    join4(host, version, serve, report(hci, &counts)).await;
}

/// Shows itself until a phone connects.
async fn advertise<'stack, 'server, C: Controller>(
    peripheral: &mut Peripheral<'stack, C, DefaultPacketPool>,
    server: &'server Server<'_>,
) -> Result<GattConnection<'stack, 'server, DefaultPacketPool>, BleHostError<C::Error>> {
    let mut data = [0; 31];
    let flags = AdStructure::Flags(LE_GENERAL_DISCOVERABLE | BR_EDR_NOT_SUPPORTED);
    let name = AdStructure::CompleteLocalName(NAME.as_bytes());
    let length = AdStructure::encode_slice(&[flags, name], &mut data)?;
    let advertisement = Advertisement::ConnectableScannableUndirected {
        adv_data: &data[..length],
        scan_data: &[],
    };
    let advertiser = peripheral
        .advertise(&Default::default(), advertisement)
        .await?;
    println!("a phone can now see \"{NAME}\"");
    Ok(advertiser.accept().await?.with_attribute_server(server)?)
}

/// Returns when the connection has ended.
async fn use_connection(
    connection: &GattConnection<'_, '_, DefaultPacketPool>,
    server: &Server<'_>,
    counts: &Counts,
) {
    let start = Instant::now();
    counts.since.set(Some(start));
    add_one(&counts.connections);
    println!("connected: {:?}", connection.raw().params());

    let send = async {
        let mut ticks = Ticker::every(Duration::from_secs(1));
        let seconds = &server.test.seconds;
        loop {
            ticks.next().await;
            let now = Instant::now().as_secs() as u32;
            // Only to a phone that has subscribed.
            match seconds.notify(connection, &now, true).await {
                Ok(()) if seconds.should_notify(connection) => add_one(&counts.notified),
                Ok(()) => {}
                Err(error) => println!("not sent: {error:?}"),
            }
        }
    };
    let events = async {
        loop {
            match connection.next().await {
                GattConnectionEvent::Disconnected { reason } => return reason,
                GattConnectionEvent::PairingComplete { security_level, .. } => {
                    add_one(&counts.paired);
                    println!("paired: {security_level:?}");
                }
                GattConnectionEvent::PairingFailed(error) => {
                    add_one(&counts.pairing_failed);
                    println!("pairing failed: {error:?}");
                }
                GattConnectionEvent::ConnectionParamsUpdated {
                    conn_interval,
                    supervision_timeout,
                    ..
                } => println!(
                    "the phone now meets us every {} ms, and is lost after {} ms",
                    conn_interval.as_millis(),
                    supervision_timeout.as_millis()
                ),
                GattConnectionEvent::Gatt { event } => match event.accept() {
                    Ok(reply) => reply.send().await,
                    Err(error) => println!("no answer: {error:?}"),
                },
                _ => {}
            }
        }
    };
    let reason = match select(events, send).await {
        embassy_futures::select::Either::First(reason) => reason,
        embassy_futures::select::Either::Second(never) => never,
    };

    let lasted = start.elapsed();
    counts.since.set(None);
    counts.total.update(|total| total + lasted);
    counts.longest.update(|longest| longest.max(lasted));
    let on_purpose = [
        Status::REMOTE_USER_TERMINATED_CONN,
        Status::REMOTE_DEVICE_TERMINATED_CONN_LOW_RESOURCES,
        Status::REMOTE_DEVICE_TERMINATED_CONN_POWER_OFF,
        Status::CONN_TERMINATED_BY_LOCAL_HOST,
    ];
    let seconds = lasted.as_secs();
    if on_purpose.contains(&reason) {
        println!("the connection was ended after {seconds} s: {reason:?}");
    } else {
        add_one(&counts.lost);
        println!("the connection was LOST after {seconds} s: {reason:?}");
    }
}

/// Prints every minute, and once when a connection has lasted long enough.
async fn report(hci: &Hci<Radio>, counts: &Counts) {
    let mut seconds = Ticker::every(Duration::from_secs(1));
    let mut seen = 0_u64;
    let mut reached = false;
    for second in 1_u32.. {
        seconds.next().await;
        for (number, (name, calls)) in callbacks().enumerate() {
            // The start itself is the business of the `radio-start` example.
            if calls > 0 && seen & 1 << number == 0 {
                seen |= 1 << number;
                if second > 1 {
                    println!("the controller calls {name} for the first time");
                }
            }
        }
        let now = counts.since.get().map_or(Duration::MIN, |s| s.elapsed());
        let done = !reached && now >= GOAL;
        if second.is_multiple_of(60) || done {
            print(hci, counts, now);
        }
        if done {
            reached = true;
            println!(
                "bluetooth: ok, one connection has lasted {} s",
                now.as_secs()
            );
        }
    }
}

fn print(hci: &Hci<Radio>, counts: &Counts, now: Duration) {
    println!(
        "after {} s: connected for {} s, longest {} s, all {} s",
        Instant::now().as_secs(),
        now.as_secs(),
        now.max(counts.longest.get()).as_secs(),
        (counts.total.get() + now).as_secs()
    );
    println!(
        "  connections {}, lost {}, paired {}, pairing failed {}, numbers sent {}",
        counts.connections.get(),
        counts.lost.get(),
        counts.paired.get(),
        counts.pairing_failed.get(),
        counts.notified.get()
    );
    println!(
        "  radio heap: {:?}, credits refused: {}",
        heap_use(),
        hci.credits_refused()
    );
    for thread in (0..MAX_THREADS).filter_map(info) {
        println!(
            "  stack of {}: {} of {}",
            thread.name, thread.stack_used, thread.stack_size
        );
    }
}
