//! Calls a driver in C on the chip, from two threads at once. The sensor is simulated in this program,
//! so nothing has to be connected, and it also runs in the emulator. It shows that Rust and C call each
//! other in the right way here. It does not show that the driver works with a real sensor.
//!
//! `scripts/run.sh c-driver-test 20 "c driver tests done"`
#![no_std]
#![no_main]

use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

use auris::{
    Deadline, Duration, Priority, Queue, Stack, Thread, ThreadCx,
    embedded_hal::{
        delay::DelayNs,
        i2c::{ErrorKind, ErrorType, I2c, NoAcknowledgeSource::Address, Operation},
    },
    println,
};
use auris_sht3x::{ADDRESS, Error, OTHER_ADDRESS, Reading, Sht3x};

static STACK: Stack<4096> = Stack::new();
static TEST: Thread = Thread::new("test", Priority::new(5), &STACK, test);
/// More urgent, so that it comes in between while the first one is inside the C code.
static OTHER_STACK: Stack<4096> = Stack::new();
static OTHER: Thread = Thread::new("other", Priority::new(6), &OTHER_STACK, other);
static START: Queue<(), 1> = Queue::new();
static RIGHT: Queue<u32, 1> = Queue::new();
static STOP: AtomicBool = AtomicBool::new(false);

auris::app!(TEST, OTHER);

const ROUNDS: u32 = 100;
const NOBODY: ErrorKind = ErrorKind::NoAcknowledge(Address);

/// A bus with one sensor.
struct Sensor<'a> {
    cx: &'a ThreadCx,
    address: u8,
    /// How long each transfer takes.
    transfer: Duration,
    /// As the sensor sends them.
    temperature: u16,
    humidity: u16,
    /// This byte of the answer is wrong.
    damaged: Option<usize>,
}

fn checksum([high, low]: [u8; 2]) -> u8 {
    let mut rest = u32::from(u16::from_be_bytes([!high, low])) << 8;
    for bit in (8..24).rev() {
        if rest >> bit & 1 == 1 {
            rest ^= 0x131 << (bit - 8);
        }
    }
    rest as u8
}

impl ErrorType for Sensor<'_> {
    type Error = ErrorKind;
}

impl I2c for Sensor<'_> {
    fn transaction(&mut self, address: u8, all: &mut [Operation]) -> Result<(), ErrorKind> {
        if self.transfer > Duration::from_micros(0) {
            self.cx.sleep(self.transfer);
        }
        if address != self.address {
            return Err(NOBODY);
        }
        match all {
            [Operation::Write([0x24, 0x00])] => {}
            [Operation::Read(to)] => {
                let [t, h] = [self.temperature, self.humidity].map(u16::to_be_bytes);
                to.copy_from_slice(&[t[0], t[1], checksum(t), h[0], h[1], checksum(h)]);
                if let Some(at) = self.damaged {
                    to[at] ^= 0x10;
                }
            }
            _ => return Err(ErrorKind::Other),
        }
        Ok(())
    }
}

struct Sleep<'a>(&'a ThreadCx);

impl DelayNs for Sleep<'_> {
    fn delay_ns(&mut self, ns: u32) {
        self.0
            .sleep(Duration::from_micros(u64::from(ns.div_ceil(1000))));
    }
}

struct NoDelay;

impl DelayNs for NoDelay {
    fn delay_ns(&mut self, _: u32) {}
}

fn sensor(cx: &ThreadCx) -> Sensor<'_> {
    Sensor {
        cx,
        address: ADDRESS,
        transfer: Duration::from_micros(0),
        temperature: 0,
        humidity: 0,
        damaged: None,
    }
}

/// The formulas of the datasheet, with large numbers.
fn expected(temperature: u16, humidity: u16) -> Reading {
    let scaled = |all: u64, raw: u16| (all * u64::from(raw) + 32767) / 65535;
    Reading {
        millicelsius: scaled(175_000, temperature) as i32 - 45_000,
        millipercent: scaled(100_000, humidity) as u32,
    }
}

/// Measures without any pause. How many of the answers gave wrong numbers.
fn wrong(cx: &ThreadCx, answers: impl Iterator<Item = u16>) -> u32 {
    let mut wrong = 0;
    for raw in answers {
        let mut bus = sensor(cx);
        (bus.temperature, bus.humidity) = (raw, !raw);
        let found = Sht3x::new(bus, ADDRESS).measure(&mut NoDelay);
        wrong += u32::from(found != Ok(expected(raw, !raw)));
    }
    wrong
}

/// How many of the rounds gave the right numbers. The transfers and the pause let others run.
fn rounds(cx: &ThreadCx, transfer_us: u64, first: u16) -> u32 {
    let mut right = 0;
    for round in 0..ROUNDS as u16 {
        let (temperature, humidity) = (first + round * 7, first ^ round);
        let mut bus = sensor(cx);
        bus.transfer = Duration::from_micros(transfer_us);
        (bus.temperature, bus.humidity) = (temperature, humidity);
        let found = Sht3x::new(bus, ADDRESS).measure(&mut Sleep(cx));
        right += u32::from(found == Ok(expected(temperature, humidity)));
    }
    right
}

fn other(cx: ThreadCx) -> ! {
    // Comes in between at another place each time, also inside the loops that the C compiler makes
    // with registers of the chip that Rust does not use.
    let _ = START.receive(&cx, Deadline::NEVER);
    let (mut visits, mut bad) = (0, 0);
    while !STOP.load(Relaxed) {
        cx.sleep(Duration::from_micros(97 + visits % 13));
        bad += wrong(&cx, [visits as u16].into_iter());
        visits += 1;
    }
    println!("came in between {visits} times");
    let many = if bad == 0 { visits as u32 } else { 0 };
    let _ = RIGHT.send(&cx, many, Deadline::NEVER);

    let _ = START.receive(&cx, Deadline::NEVER);
    let right = rounds(&cx, 370, 50_000);
    let _ = RIGHT.send(&cx, right, Deadline::NEVER);
    cx.exit()
}

fn test(cx: ThreadCx) -> ! {
    let mut failed = 0;
    let mut check = |passed: bool, name: &str| {
        println!("{} {name}", if passed { "pass" } else { "FAIL" });
        failed += u32::from(!passed);
    };

    let start = cx.now();
    let mut bus = sensor(&cx);
    (bus.temperature, bus.humidity) = (0x6666, 0x8000);
    let found = Sht3x::new(bus, ADDRESS).measure(&mut Sleep(&cx));
    let took = (cx.now() - start).as_micros();
    println!("{found:?} in {took} us");
    let right = Reading {
        millicelsius: 25_000,
        millipercent: 50_001,
    };
    check(found == Ok(right), "a reading comes back from C");
    check(
        (16_000..18_000).contains(&took),
        "C waits through the thread",
    );

    let within = |ms| Deadline::at(cx.now() + Duration::from_millis(ms));
    let sent = START.send(&cx, (), Deadline::NOW).is_ok();
    let bad = wrong(&cx, (0..=u16::MAX).step_by(5));
    STOP.store(true, Relaxed);
    let visits = RIGHT.receive(&cx, within(1000));
    check(
        bad == 0,
        "every fifth possible answer has the right numbers",
    );
    check(
        sent && visits.is_ok_and(|visits| visits > 100),
        "another thread may come in between at any place in the C code",
    );

    let errors = (0..6).all(|at| {
        let mut bus = sensor(&cx);
        bus.damaged = Some(at);
        Sht3x::new(bus, ADDRESS).measure(&mut NoDelay) == Err(Error::Checksum)
    });
    check(errors, "a damaged answer is an error");
    check(
        Sht3x::new(sensor(&cx), OTHER_ADDRESS).measure(&mut NoDelay) == Err(Error::Bus(NOBODY)),
        "the error of the bus comes back through C",
    );
    check(
        Sht3x::new(sensor(&cx), 0x29).measure(&mut NoDelay) == Err(Error::WrongAddress(0x29)),
        "a wrong address is refused",
    );

    let sent = START.send(&cx, (), Deadline::NOW).is_ok();
    let mine = rounds(&cx, 230, 1000);
    let others = RIGHT.receive(&cx, within(5000));
    println!("{mine} and {others:?} of {ROUNDS} rounds were right");
    check(
        sent && mine == ROUNDS && others == Ok(ROUNDS),
        "two threads are in the C code at once",
    );

    let threads = (0..auris::MAX_THREADS).filter_map(auris::info);
    for thread in threads.filter(|t| t.name == "test") {
        println!(
            "used {} of {} bytes of stack",
            thread.stack_used, thread.stack_size
        );
    }
    match failed {
        0 => println!("c driver tests done, all passed"),
        _ => println!("c driver tests done, FAILED"),
    }
    cx.exit()
}
