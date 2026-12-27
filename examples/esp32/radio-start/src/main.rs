//! Starts the Bluetooth controller without a host, talks to it, and reports what it used: its
//! memory, its stack, and each callback of the closed library. Advertises as "Auris" and listens
//! for a few seconds. If the calibration was new, it starts once more, which has to reuse it.
#![no_std]
#![no_main]

use auris::{Deadline, Duration, Priority, Stack, Thread, ThreadCx, println};
use auris_chip_esp32::{
    flash::RomFlash,
    reset::{self, Reset},
    watchdog,
};
use auris_kernel::{MAX_THREADS, info};
use auris_kernel_esp32::flash::WindowedFlash;
use auris_radio_esp32::{
    Calibration, Radio, callbacks, dropped_reports, heap_use, replaced_functions,
};

static STACK: Stack<8192> = Stack::new();
static MAIN: Thread = Thread::new("main", Priority::new(5), &STACK, main);
auris::app!(MAIN);

const RESET: u16 = 0x0C03;
const SET_EVENT_MASK: u16 = 0x0C01;
const READ_VERSION: u16 = 0x1001;
const READ_ADDRESS: u16 = 0x1009;
const SET_ADVERTISING: u16 = 0x2006;
const SET_ADVERTISING_DATA: u16 = 0x2008;
const ENABLE_ADVERTISING: u16 = 0x200A;
const SET_SCAN: u16 = 0x200B;
const ENABLE_SCAN: u16 = 0x200C;

const COMMAND: u8 = 1;
const EVENT: u8 = 4;
const COMMAND_COMPLETE: u8 = 0x0E;
const LE_EVENT: u8 = 0x3E;

fn main(cx: ThreadCx) -> ! {
    let before = cx.now();
    // SAFETY: nothing else in this program uses flash commands.
    let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
    let (radio, calibration) = match Radio::start(&cx, &mut flash) {
        Ok(started) => started,
        Err(error) => {
            report();
            panic!("the radio did not start: {error:?}");
        }
    };
    let took = (cx.now() - before).as_micros() / 1000;
    println!("the controller runs after {took} ms, calibration: {calibration:?}");
    let replaced = replaced_functions();
    println!("{replaced} functions in the ROM have a newer one");
    assert!(replaced > 0, "`patch_apply` did nothing");

    command(&cx, &radio, RESET, &[]);
    command(&cx, &radio, READ_VERSION, &[]);
    command(&cx, &radio, READ_ADDRESS, &[]);
    // The default, and Bluetooth LE events, which it leaves out.
    let mask = 0x2000_1FFF_FFFF_FFFF_u64.to_le_bytes();
    command(&cx, &radio, SET_EVENT_MASK, &mask);
    advertise(&cx, &radio);
    listen(&cx, &radio);
    report();

    let second = reset::reason() == Reset::Software;
    // The library may refuse good data now and then. It was stored and read back all the same.
    if calibration == Calibration::Reused || second && calibration == Calibration::MeasuredAgain {
        println!("radio-start: ok");
    } else if second {
        panic!("the calibration of the first start was not found");
    } else {
        println!("starting again, to reuse the calibration");
        cx.sleep(Duration::from_millis(100));
        watchdog::reset();
    }
    loop {
        cx.sleep(Duration::from_millis(1000));
    }
}

/// Sends a command, waits for its answer and prints it.
fn command(cx: &ThreadCx, radio: &Radio, code: u16, values: &[u8]) {
    let limit = Deadline::at(cx.now() + Duration::from_millis(1000));
    let mut packet = [0; 64];
    let [low, high] = code.to_le_bytes();
    packet[..4].copy_from_slice(&[COMMAND, low, high, values.len() as u8]);
    packet[4..][..values.len()].copy_from_slice(values);
    if let Err(error) = radio.send(cx, &packet[..4 + values.len()], limit) {
        panic!("command {code:#06x} was not sent: {error:?}");
    }
    loop {
        let Ok(answer) = radio.receive(cx, limit) else {
            panic!("no answer to command {code:#06x}");
        };
        // The type, the event, its length, how many commands may follow, the command, the status.
        if let [EVENT, COMMAND_COMPLETE, _, _, l, h, status, rest @ ..] = &*answer
            && [*l, *h] == [low, high]
        {
            assert!(*status == 0, "command {code:#06x} failed: {status:#04x}");
            println!("command {code:#06x}: ok {rest:02x?}");
            return;
        }
    }
}

/// Every 100 ms on all three channels, and nobody can connect.
fn advertise(cx: &ThreadCx, radio: &Radio) {
    let interval = 160_u16.to_le_bytes();
    let mut values = [0; 15];
    values[..2].copy_from_slice(&interval);
    values[2..4].copy_from_slice(&interval);
    values[4] = 3;
    values[13] = 7;
    command(cx, radio, SET_ADVERTISING, &values);

    // How many bytes count, then: Bluetooth LE only, and the name.
    let data = b"\x0A\x02\x01\x04\x06\x09Auris";
    let mut values = [0; 32];
    values[..data.len()].copy_from_slice(data);
    command(cx, radio, SET_ADVERTISING_DATA, &values);
    command(cx, radio, ENABLE_ADVERTISING, &[1]);
}

/// Counts what other devices send for 5 seconds. Does not print who they are.
fn listen(cx: &ThreadCx, radio: &Radio) {
    // Only listens, 10 ms out of every 20.
    command(cx, radio, SET_SCAN, &[0, 32, 0, 16, 0, 0, 0]);
    command(cx, radio, ENABLE_SCAN, &[1, 0]);
    let end = Deadline::at(cx.now() + Duration::from_millis(5000));
    let mut heard = 0;
    while let Ok(packet) = radio.receive(cx, end) {
        heard += u32::from(packet[..2] == [EVENT, LE_EVENT]);
    }
    command(cx, radio, ENABLE_SCAN, &[0, 0]);
    println!(
        "heard {heard} advertisements while advertising, and dropped {}",
        dropped_reports()
    );
}

fn report() {
    println!("callbacks that were called:");
    for (name, calls) in callbacks().filter(|(_, calls)| *calls > 0) {
        println!("  {name}: {calls}");
    }
    println!("callbacks that were never called:");
    for (name, _) in callbacks().filter(|(_, calls)| *calls == 0) {
        println!("  {name}");
    }
    println!("radio heap: {:?}", heap_use());
    for thread in (0..MAX_THREADS).filter_map(info) {
        println!(
            "stack of {}: {} of {}",
            thread.name, thread.stack_used, thread.stack_size
        );
    }
}
