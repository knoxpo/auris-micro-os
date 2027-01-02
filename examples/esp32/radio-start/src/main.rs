//! Starts the Bluetooth controller without a host, talks to it, and reports what it used: its
//! memory, its stack, and each callback of the closed library. Advertises as "Auris" and listens
//! for a few seconds. If the calibration was new, it starts once more, which has to reuse it.
//!
//! With the feature `second-core`, core 1 calculates all the time beside it, and it listens for a minute:
//! `AURIS_FEATURES=example-esp32-radio-start/second-core scripts/run.sh radio-start 150 "radio-start: ok"`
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

/// Core 1 beside the radio. Nothing of it touches the radio.
#[cfg(feature = "second-core")]
mod busy {
    use core::{
        hint::black_box,
        sync::atomic::{AtomicU32, Ordering::SeqCst},
    };

    use auris::ThreadCx;
    use auris_kernel_esp32::second_core::{self, SecondCoreCx, SecondCoreStack};

    static STACK: SecondCoreStack<4096> = SecondCoreStack::new();
    /// How often core 1 has added up its table, and how often the sum was wrong.
    static SUMS: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

    /// 64 KiB, twice as much as the cache can hold.
    const WORDS: usize = 16384;
    static TABLE: [u32; WORDS] = {
        let mut table = [1; WORDS];
        let mut n = 1;
        while n < WORDS {
            table[n] = next(table[n - 1]);
            n += 1;
        }
        table
    };
    const fn next(word: u32) -> u32 {
        word.wrapping_mul(0x0101_4A35).wrapping_add(0x9E37_79B9)
    }
    const RIGHT: u32 = {
        let (mut sum, mut word, mut n) = (0u32, 1, 0);
        while n < WORDS {
            sum = sum.rotate_left(1).wrapping_add(word);
            word = next(word);
            n += 1;
        }
        sum
    };

    pub fn start(cx: &ThreadCx) {
        second_core::start(cx, &STACK, work);
    }

    fn work(_: SecondCoreCx) -> ! {
        loop {
            let words = black_box(&TABLE).iter();
            let sum = words.fold(0u32, |sum, &word| sum.rotate_left(1).wrapping_add(word));
            SUMS[1].fetch_add(u32::from(sum != RIGHT), SeqCst);
            SUMS[0].fetch_add(1, SeqCst);
        }
    }

    pub fn sums() -> [u32; 2] {
        SUMS.each_ref().map(|n| n.load(SeqCst))
    }
}

const LISTEN_MS: u64 = if cfg!(feature = "second-core") {
    60_000
} else {
    5000
};

fn main(cx: ThreadCx) -> ! {
    #[cfg(feature = "second-core")]
    busy::start(&cx);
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
        // `scripts/test_log.py` looks for this line, or it takes the restart for a fault.
        println!("     restarting");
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

/// Counts what other devices send for [`LISTEN_MS`]. Does not print who they are.
fn listen(cx: &ThreadCx, radio: &Radio) {
    // Only listens, 10 ms out of every 20.
    command(cx, radio, SET_SCAN, &[0, 32, 0, 16, 0, 0, 0]);
    command(cx, radio, ENABLE_SCAN, &[1, 0]);
    let end = Deadline::at(cx.now() + Duration::from_millis(LISTEN_MS));
    #[cfg(feature = "second-core")]
    let [before, _] = busy::sums();
    let mut heard = 0;
    while let Ok(packet) = radio.receive(cx, end) {
        heard += u32::from(packet[..2] == [EVENT, LE_EVENT]);
    }
    command(cx, radio, ENABLE_SCAN, &[0, 0]);
    println!(
        "heard {heard} advertisements while advertising, and dropped {}",
        dropped_reports()
    );
    #[cfg(feature = "second-core")]
    {
        let [sums, wrong] = busy::sums();
        println!(
            "meanwhile core 1 added up its table {} times, and {wrong} sums were wrong",
            sums - before
        );
        assert!(
            sums - before > 1000 && wrong == 0,
            "core 1 did not go on beside the radio"
        );
    }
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
