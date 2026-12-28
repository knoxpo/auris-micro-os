//! The program that `scripts/package_test.sh` puts into a project outside this repository.
#![no_std]
#![no_main]

use core::cell::RefCell;

use auris::{
    Duration, Priority, Stack, Thread, ThreadCx,
    embedded_hal::{
        delay::DelayNs,
        i2c::{ErrorKind, ErrorType, I2c, Operation},
    },
    println,
};
use climate::Sht3x;
use distance::Vl53l0x;

auris::board!();

static STACK: Stack<4096> = Stack::new();
static TEST: Thread = Thread::new("test", Priority::new(5), &STACK, test);
auris::app!(TEST);

struct Sleep<'a>(&'a ThreadCx);

impl DelayNs for Sleep<'_> {
    fn delay_ns(&mut self, ns: u32) {
        self.0
            .sleep(Duration::from_micros(u64::from(ns.div_ceil(1000))));
    }
}

/// A bus with both sensors, as their drivers see them.
struct Simulated {
    registers: RefCell<[u8; 256]>,
    millimeters: u16,
}

impl ErrorType for &Simulated {
    type Error = ErrorKind;
}

impl I2c for &Simulated {
    fn transaction(&mut self, address: u8, all: &mut [Operation]) -> Result<(), ErrorKind> {
        let mut registers = self.registers.borrow_mut();
        match (address, all) {
            (0x29, [Operation::Write([0x0B, 1])]) => registers[0x13] = 0,
            // The measurement is done at once.
            (0x29, [Operation::Write([0x00, 1])]) => {
                registers[0x14] = 11 << 3;
                registers[0x1E..0x20].copy_from_slice(&self.millimeters.to_be_bytes());
                registers[0x13] = registers[0x0A];
            }
            (0x29, [Operation::Write([register, value])]) => {
                registers[usize::from(*register)] = *value;
            }
            (0x29, [Operation::Write([register]), Operation::Read(to)]) => {
                let from = usize::from(*register);
                to.copy_from_slice(&registers[from..from + to.len()]);
            }
            (0x44, [Operation::Write([0x24, 0x00])]) => {}
            // 0xBEEF with the checksum 0x92 is the example that the maker gives.
            (0x44, [Operation::Read(to)]) => {
                to.copy_from_slice(&[0xBE, 0xEF, 0x92, 0xBE, 0xEF, 0x92]);
            }
            _ => return Err(ErrorKind::Other),
        }
        Ok(())
    }
}

fn check(passed: bool, name: &str) {
    println!("{} {name}", if passed { "pass" } else { "FAIL" });
}

fn test(cx: ThreadCx) -> ! {
    let board = board::Board::take();
    check(board.is_some(), "the board is there");

    let bus = Simulated {
        registers: RefCell::new([0; 256]),
        millimeters: 456,
    };
    bus.registers.borrow_mut()[0xC0] = 0xEE;
    let found = Vl53l0x::new(&bus).measure(&mut Sleep(&cx));
    println!("{found:?}");
    check(
        found.is_ok_and(|d| d.millimeters == 456),
        "the driver in Rust measures with a simulated sensor",
    );
    let found = Sht3x::new(&bus, climate::ADDRESS).measure(&mut Sleep(&cx));
    println!("{found:?}");
    check(
        found.is_ok_and(|r| r.millicelsius == 85_523 && r.millipercent == 74_585),
        "the driver in C measures with a simulated sensor",
    );

    if let Some(board) = board {
        let found = Vl53l0x::new(board.distance.bus.in_thread(&cx)).measure(&mut Sleep(&cx));
        println!("{found:?}");
        check(
            matches!(found, Err(distance::Error::Bus(e)) if nobody(&e)),
            "the driver in Rust finds nobody on the real bus",
        );
        let climate = board.climate;
        let found =
            Sht3x::new(climate.bus.in_thread(&cx), climate.address).measure(&mut Sleep(&cx));
        println!("{found:?}");
        check(
            matches!(found, Err(climate::Error::Bus(e)) if nobody(&e)),
            "the driver in C finds nobody on the real bus",
        );
    }
    println!("package tests done");
    loop {
        cx.sleep(Duration::from_millis(1000));
    }
}

fn nobody(error: &impl auris::embedded_hal::i2c::Error) -> bool {
    matches!(error.kind(), ErrorKind::NoAcknowledge(_))
}
