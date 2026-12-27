//! Shows what controller 0 reports and when, next to the two lines. Checks nothing: it is for
//! reading, when a test above fails or the driver is about to rely on something.
//!
//! It drives the controller itself, because the driver goes on at once and hides these moments.
//! Each line is a change of a line, an event, the state of the controller or its FIFO:
//! nanoseconds since the start of the list, clock, data, `INT_RAW`, `SR`.
//!
//! In `INT_RAW`, 0x008 is the pause, 0x080 the stop and 0x400 a missing answer. In `SR`, bit 0 is
//! the level at the last answer, bits 18 to 23 count the bytes left to send.

use auris_chip_esp32::{
    cpu,
    i2c::{Bus, I2c, Spin},
    pin::{Pin, Pull},
    reg,
};
use auris_runtime_esp32::println;

use crate::{
    CLOCK, DATA,
    device::ADDRESS,
    lines::{PRETEND, bus, unwatch, watch},
    pretend, wait_us,
};

const BASE: usize = 0x3FF5_3000;
const CONTROL: usize = BASE + 0x04;
const STATUS: usize = BASE + 0x08;
const FIFO_CONFIG: usize = BASE + 0x18;
const INT_RAW: usize = BASE + 0x20;
const INT_CLEAR: usize = BASE + 0x24;
const COMMANDS: usize = BASE + 0x58;
const FIFO_WRITE: usize = 0x6001_301C;
const MASTER: u32 = 0x113;
const GO: u32 = 1 << 5;

const START: u32 = 0;
const WRITE_ONE: u32 = 1 << 11 | 1 << 8 | 1;
const STOP: u32 = 3 << 11;
const PAUSE: u32 = 4 << 11;

const CYCLES_PER_US: u32 = 240;
const ROOM: usize = 120;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Seen {
    clock: bool,
    data: bool,
    events: u32,
    status: u32,
}

fn look() -> Seen {
    // SAFETY: reading these two registers changes nothing.
    let (events, status) = unsafe { (reg::read(INT_RAW), reg::read(STATUS)) };
    Seen {
        clock: CLOCK.read(),
        data: DATA.read(),
        events,
        status,
    }
}

/// Runs one list of commands, as the driver does, and notes each change for `us` microseconds.
/// The time starts before the registers are written, and `go` is when the list starts.
fn list(_owner: &I2c<Spin>, name: &str, commands: [u32; 3], byte: Option<u8>, us: u32) {
    let nothing = Seen {
        clock: false,
        data: false,
        events: 0,
        status: 0,
    };
    let mut seen = [(0, nothing); ROOM];
    let before = look();
    let mut count = 0;
    let from = cpu::cycles();
    // SAFETY: `_owner` has the controller and runs no transfer, and the values are those that its
    // driver uses. One byte fits into the empty FIFO.
    unsafe {
        reg::write(CONTROL, MASTER);
        reg::write(FIFO_CONFIG, 3 << 12);
        reg::write(FIFO_CONFIG, 0);
        reg::write(INT_CLEAR, 0x1FFF);
        for (n, command) in commands.into_iter().enumerate() {
            reg::write(COMMANDS + 4 * n, command);
        }
        if let Some(byte) = byte {
            reg::write(FIFO_WRITE, byte.into());
        }
        reg::read(STATUS);
    }
    let ready = look();
    let go = cpu::cycles().wrapping_sub(from);
    // SAFETY: as above.
    unsafe { reg::write(CONTROL, MASTER | GO) };
    let mut last = ready;
    let mut looks = 0;
    loop {
        let time = cpu::cycles().wrapping_sub(from);
        if time > us * CYCLES_PER_US {
            break;
        }
        let now = look();
        looks += 1;
        // Bits 28 to 30 of the status change several times in each clock and say nothing new.
        let same = Seen {
            status: now.status & !(7 << 28) | last.status & 7 << 28,
            ..now
        } == last;
        if !same && count < ROOM {
            seen[count] = (time, now);
            count += 1;
        }
        if !same {
            last = now;
        }
    }
    println!(
        "trace {name}: {count} changes, a look each {} ns",
        us * 1000 / looks.max(1)
    );
    show("before", 0, before);
    show("go", go, ready);
    for &(time, seen) in &seen[..count] {
        show("", time, seen);
    }
    if count == ROOM {
        println!("  no room for more");
    }
}

fn show(note: &str, time: u32, seen: Seen) {
    // At 240 MHz a cycle takes 25/6 ns.
    let ns = u64::from(time) * 25 / 6;
    let (clock, data) = (u8::from(seen.clock), u8::from(seen.data));
    let (events, status) = (seen.events, seen.status);
    println!("  {ns:>8} {clock} {data} {events:#05x} {status:#010x} {note}");
}

/// How long the chip's own pull-up needs to raise the bare pin until it reads as high.
fn rise(pin: Pin) {
    pin.open_drain(false, Pull::Up);
    let mut longest = 0;
    let mut shortest = u32::MAX;
    for _ in 0..16 {
        pin.set(false);
        wait_us(20);
        let took = cpu::masked(|| {
            let from = cpu::cycles();
            pin.set(true);
            while !pin.read() && cpu::cycles().wrapping_sub(from) < 50 * CYCLES_PER_US {}
            cpu::cycles().wrapping_sub(from)
        });
        longest = longest.max(took);
        shortest = shortest.min(took);
    }
    pin.input(Pull::Up);
    let (from, to) = (shortest * 25 / 6, longest * 25 / 6);
    println!("trace pin {} rises in {from} to {to} ns", pin.number());
}

pub fn run() {
    rise(CLOCK);
    rise(DATA);

    const ADDRESSED: [u32; 3] = [START, WRITE_ONE, PAUSE];
    const NOBODY: Option<u8> = Some((ADDRESS + 1) << 1);
    // What reports the missing answer: the pause itself when it gets time, or the next list?
    for (name, hz, us) in [
        ("nobody, 100 kHz", 100_000, 300),
        ("nobody, 400 kHz", 400_000, 150),
        ("nobody, 10 kHz", 10_000, 1_500),
    ] {
        let i2c = bus(Bus::Zero, hz);
        list(&i2c, name, ADDRESSED, NOBODY, us);
        list(&i2c, "then a stop", [STOP, PAUSE, PAUSE], None, 200);
    }
    // Whether the other steps that can follow report it before they move a line.
    let i2c = bus(Bus::Zero, 100_000);
    list(&i2c, "nobody", ADDRESSED, NOBODY, 200);
    list(
        &i2c,
        "then a byte",
        [WRITE_ONE, PAUSE, PAUSE],
        Some(0x55),
        200,
    );
    drop(i2c);
    let i2c = bus(Bus::Zero, 100_000);
    list(&i2c, "nobody", ADDRESSED, NOBODY, 200);
    list(&i2c, "then a new start", ADDRESSED, NOBODY, 200);
    drop(i2c);

    // The same with answers, for comparison: address accepted, byte accepted, byte refused.
    let i2c = bus(Bus::Zero, 10_000);
    watch(PRETEND);
    let byte = [WRITE_ONE, PAUSE, PAUSE];
    list(&i2c, "device", ADDRESSED, Some(ADDRESS << 1), 1_500);
    list(&i2c, "accepts a byte", byte, Some(4), 1_500);
    pretend::accept(0);
    list(&i2c, "refuses a byte", byte, Some(5), 1_500);
    pretend::accept(usize::MAX);
    list(&i2c, "then a stop", [STOP, PAUSE, PAUSE], None, 500);
    unwatch();
    // Dropping the bus resets the controller and lets go of both lines.
}
