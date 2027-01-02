//! The distance sensor VL53L0X from STMicroelectronics (ST) on an I2C bus. Uses no heap, and
//! 12 bytes for an answer.
//!
//! With a clock, it provides `sensor.distance.v1`: see [`Vl53l0x::with_clock`].
//!
//! # Where the numbers come from
//! ST's datasheet DS11555 has the address and the model number, but no register to measure with.
//! It points to ST's own C code instead, "VL53L0X API" (STSW-IMG005), copyright 2016
//! STMicroelectronics International N.V., with a BSD licence of three clauses. The other numbers
//! here are facts read in that code, and no code of it is copied: the register numbers and the
//! reasons in `vl53l0x_device.h`, the order of the answer in `vl53l0x_api.c`, and the place of the
//! reason in `vl53l0x_api_core.c`.
//!
//! # What is left out
//! This driver uses the sensor as it is after power on, so the range and accuracy in the datasheet
//! are not promised. ST's code does more:
//!
//! - It first writes a long list of settings that nobody explains.
//! - It measures the sensor's own errors.
//! - It switches the sensor's pins to 2.8 V, if it is built for that.
//! - It reads a value from the sensor once, and before each start it writes that back between six
//!   other writes, all without an explanation.
//! - It takes a report back with 1 and then 0. Here it is only 1.
//!
//! If a real sensor ends in [`Error::NotReady`] or [`Error::Timeout`], look at the last two first.
#![no_std]
#![forbid(unsafe_code)]

use embedded_hal::{delay::DelayNs, i2c::I2c};

mod class;
pub use class::WithClock;

/// The sensor has this address after each reset. This driver does not change it.
pub const ADDRESS: u8 = 0x29;

/// Starts one measurement, with 1.
const START: u8 = 0x00;
/// What makes the sensor report. 4 is a new result.
const REPORT_WHEN: u8 = 0x0A;
/// 1 takes a report back.
const CLEAR: u8 = 0x0B;
/// The lowest three bits are not 0 if there is a report.
const REPORT: u8 = 0x13;
/// The answer: 12 bytes, high byte first.
const RESULT: u8 = 0x14;
/// Always reads as [`MODEL`].
const MODEL_ID: u8 = 0xC0;
const MODEL: u8 = 0xEE;

/// A measurement takes about 33 ms.
const POLL_MS: u32 = 5;
const POLLS: u32 = 100;
/// ST's code tries as often.
const CLEAR_TRIES: u32 = 3;
/// Values from here on mean that nothing was in reach.
const FAR_MM: u16 = 8190;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Distance {
    pub millimeters: u16,
    /// How much of its own light the sensor got back. A small number is an uncertain distance. The
    /// unit is a million light particles in a second, divided by 128.
    pub signal: u16,
    /// Light from elsewhere, in the same unit.
    pub ambient: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error<E> {
    /// The bus failed, or nothing answered at the address.
    Bus(E),
    /// Something else has the address. This is what it says it is.
    WrongModel(u8),
    /// It does not take its last result back, so a new one could not be told from it.
    NotReady,
    /// It started and did not finish within half a second.
    Timeout,
    /// It measured, and got no distance.
    NoDistance(Reason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Too little light came back: nothing there, too far, or too dark.
    WeakSignal,
    /// The answer does not fit one distance.
    Unclear,
    TooClose,
    TooFar,
    /// The sensor found a fault in its own light source.
    Fault,
    /// A number that only ST knows.
    Other(u8),
}

pub struct Vl53l0x<B> {
    bus: B,
}

impl<B: I2c> Vl53l0x<B> {
    /// Does nothing on the bus yet.
    pub const fn new(bus: B) -> Self {
        Self { bus }
    }

    /// Measures once, and takes about 40 ms. Waits half a second at most, and whatever `bus` allows
    /// for each transfer. It asks for everything again each time, so a sensor that lost its power or
    /// was plugged in later works at the next call.
    pub fn measure(&mut self, delay: &mut impl DelayNs) -> Result<Distance, Error<B::Error>> {
        let model = self.read(MODEL_ID)?;
        if model != MODEL {
            return Err(Error::WrongModel(model));
        }
        self.write(REPORT_WHEN, 4)?;
        self.clear()?;
        self.write(START, 1)?;
        self.wait(delay)?;

        let mut answer = [0; 12];
        let result = self.bus.write_read(ADDRESS, &[RESULT], &mut answer);
        result.map_err(Error::Bus)?;
        let number = |i| u16::from_be_bytes([answer[i], answer[i + 1]]);
        let millimeters = number(10);
        let reason = match answer[0] >> 3 & 0xF {
            11 if millimeters < FAR_MM => {
                return Ok(Distance {
                    millimeters,
                    signal: number(6),
                    ambient: number(8),
                });
            }
            11 => Reason::TooFar,
            1..=3 => Reason::Fault,
            4 => Reason::WeakSignal,
            6 | 9 => Reason::Unclear,
            8 | 10 => Reason::TooClose,
            other => Reason::Other(other),
        };
        Err(Error::NoDistance(reason))
    }

    fn wait(&mut self, delay: &mut impl DelayNs) -> Result<(), Error<B::Error>> {
        for _ in 0..POLLS {
            delay.delay_ms(POLL_MS);
            if self.has_report()? {
                return Ok(());
            }
        }
        Err(Error::Timeout)
    }

    fn clear(&mut self) -> Result<(), Error<B::Error>> {
        for _ in 0..CLEAR_TRIES {
            self.write(CLEAR, 1)?;
            if !self.has_report()? {
                return Ok(());
            }
        }
        Err(Error::NotReady)
    }

    fn has_report(&mut self) -> Result<bool, Error<B::Error>> {
        Ok(self.read(REPORT)? & 7 != 0)
    }

    fn read(&mut self, register: u8) -> Result<u8, Error<B::Error>> {
        let mut byte = [0];
        let result = self.bus.write_read(ADDRESS, &[register], &mut byte);
        result.map_err(Error::Bus)?;
        Ok(byte[0])
    }

    fn write(&mut self, register: u8, value: u8) -> Result<(), Error<B::Error>> {
        let result = self.bus.write(ADDRESS, &[register, value]);
        result.map_err(Error::Bus)
    }
}

#[cfg(test)]
mod tests {
    use auris_device::{Clock, Time, check};
    use embedded_hal::i2c::{
        ErrorKind::{self, *},
        ErrorType, NoAcknowledgeSource, Operation,
    };

    use super::*;

    const NOBODY: ErrorKind = NoAcknowledge(NoAcknowledgeSource::Address);

    /// A bus with a sensor. It measures only if it was told to, and for a while.
    struct Sensor {
        registers: [u8; 256],
        /// What it finds next: the status number, and millimeters.
        target: (u8, u16),
        /// Milliseconds until the running measurement is done.
        left: Option<u32>,
        takes_ms: u32,
        keeps_report: bool,
        /// The error of transfer number `fail.0`, and of all after it.
        fail: (u32, ErrorKind),
        transfers: u32,
        waited_ms: u32,
    }

    impl Sensor {
        fn new() -> Self {
            let mut registers = [0; 256];
            registers[0xC0] = 0xEE;
            Self {
                registers,
                target: (11, 123),
                left: None,
                takes_ms: 33,
                keeps_report: false,
                fail: (u32::MAX, Other),
                transfers: 0,
                waited_ms: 0,
            }
        }

        fn pass(&mut self, ms: u32) {
            self.waited_ms += ms;
            let Some(left) = &mut self.left else { return };
            *left = left.saturating_sub(ms);
            if *left == 0 {
                self.left = None;
                let (status, mm) = self.target;
                let answer = [status << 3 | 0x80, 0, 9, 9, 9, 9, 1, 2, 0, 3];
                self.registers[0x14..0x1E].copy_from_slice(&answer);
                self.registers[0x1E..0x20].copy_from_slice(&mm.to_be_bytes());
                self.registers[0x13] = self.registers[0x0A];
            }
        }
    }

    /// The bus and the clock are the same thing here, so both borrow it.
    #[derive(Clone, Copy)]
    struct Shared<'a>(&'a core::cell::RefCell<Sensor>);
    impl ErrorType for Shared<'_> {
        type Error = ErrorKind;
    }
    impl I2c for Shared<'_> {
        fn transaction(&mut self, address: u8, all: &mut [Operation]) -> Result<(), ErrorKind> {
            let mut sensor = self.0.borrow_mut();
            sensor.transfers += 1;
            if sensor.transfers >= sensor.fail.0 {
                return Err(sensor.fail.1);
            }
            assert_eq!(address, 0x29);
            match all {
                [Operation::Write([register, value])] => match (*register, *value) {
                    (0x0B, 1) if !sensor.keeps_report => sensor.registers[0x13] = 0,
                    (0x0B, 1) => {}
                    (0x00, 1) => sensor.left = Some(sensor.takes_ms),
                    (0x0A, 4) => sensor.registers[0x0A] = 4,
                    other => panic!("unexpected write {other:?}"),
                },
                [Operation::Write([register]), Operation::Read(to)] => {
                    let from = usize::from(*register);
                    to.copy_from_slice(&sensor.registers[from..from + to.len()]);
                }
                _ => panic!("unexpected transfer"),
            }
            Ok(())
        }
    }
    impl DelayNs for Shared<'_> {
        fn delay_ns(&mut self, ns: u32) {
            assert_eq!(ns % 1_000_000, 0);
            self.0.borrow_mut().pass(ns / 1_000_000);
        }
    }

    fn measure(sensor: &mut Sensor) -> Result<Distance, Error<ErrorKind>> {
        let cell = core::cell::RefCell::new(core::mem::replace(sensor, Sensor::new()));
        let mut shared = Shared(&cell);
        let result = Vl53l0x::new(shared).measure(&mut shared);
        *sensor = cell.into_inner();
        result
    }

    impl Clock for Shared<'_> {
        fn now(&self) -> Time {
            Time(u64::from(self.0.borrow().waited_ms) * 1000)
        }
    }

    #[test]
    fn it_is_a_distance_sensor() {
        let cell = core::cell::RefCell::new(Sensor::new());
        check::distance_sensor(
            || Vl53l0x::new(Shared(&cell)).with_clock(Shared(&cell)),
            |_, broken| {
                let from = if broken { 0 } else { u32::MAX };
                cell.borrow_mut().fail = (from, NOBODY);
            },
            |_, distance| {
                let target = distance.map_or((4, 20), |d| (11, d.millimeters as u16));
                cell.borrow_mut().target = target;
            },
        );
    }

    #[test]
    fn each_error_has_its_common_one() {
        use auris_device::{Error as Common, Reason as Why};
        for (error, common) in [
            (Error::Bus(NOBODY), Common::NoAnswer),
            (Error::Bus(ArbitrationLoss), Common::Bus),
            (Error::WrongModel(1), Common::WrongDevice),
            (Error::NotReady, Common::Fault),
            (Error::Timeout, Common::Timeout),
            (Error::NoDistance(Reason::Fault), Common::Fault),
            (
                Error::NoDistance(Reason::WeakSignal),
                Common::NoValue(Why::WeakSignal),
            ),
            (
                Error::NoDistance(Reason::Unclear),
                Common::NoValue(Why::Unclear),
            ),
            (
                Error::NoDistance(Reason::Other(7)),
                Common::NoValue(Why::Unclear),
            ),
            (
                Error::NoDistance(Reason::TooClose),
                Common::NoValue(Why::TooClose),
            ),
            (
                Error::NoDistance(Reason::TooFar),
                Common::NoValue(Why::TooFar),
            ),
        ] {
            assert_eq!(Common::from(error), common, "{error:?}");
        }
    }

    #[test]
    fn measures_each_time_anew() {
        let mut sensor = Sensor::new();
        let expected = Distance {
            millimeters: 123,
            signal: 0x102,
            ambient: 3,
        };
        assert_eq!(measure(&mut sensor), Ok(expected));
        assert_eq!(sensor.waited_ms, 35);
        sensor.target.1 = 456;
        assert_eq!(measure(&mut sensor).unwrap().millimeters, 456);
        // The report of a measurement that nobody read does not count for the next.
        sensor.registers[0x13] = 4;
        sensor.target.1 = 789;
        assert_eq!(measure(&mut sensor).unwrap().millimeters, 789);
    }

    #[test]
    fn no_distance_is_an_error_and_never_a_number() {
        for (target, reason) in [
            ((1, 20), Reason::Fault),
            ((2, 20), Reason::Fault),
            ((3, 20), Reason::Fault),
            ((4, 20), Reason::WeakSignal),
            ((6, 20), Reason::Unclear),
            ((9, 20), Reason::Unclear),
            ((8, 0), Reason::TooClose),
            ((10, 0), Reason::TooClose),
            ((11, 8190), Reason::TooFar),
            ((11, 65535), Reason::TooFar),
            ((0, 20), Reason::Other(0)),
            ((5, 20), Reason::Other(5)),
            ((15, 20), Reason::Other(15)),
        ] {
            let mut sensor = Sensor::new();
            sensor.target = target;
            assert_eq!(measure(&mut sensor), Err(Error::NoDistance(reason)));
        }
    }

    #[test]
    fn no_sensor_and_a_stuck_bus_fail_at_once() {
        for error in [NOBODY, Bus, ArbitrationLoss, Other] {
            let mut sensor = Sensor::new();
            sensor.fail = (1, error);
            assert_eq!(measure(&mut sensor), Err(Error::Bus(error)));
            assert_eq!((sensor.transfers, sensor.waited_ms), (1, 0));
        }
    }

    #[test]
    fn a_failure_of_any_transfer_ends_it_and_the_next_call_works() {
        let mut good = Sensor::new();
        measure(&mut good).unwrap();
        assert!(good.transfers > 6);
        for number in 1..=good.transfers {
            let mut sensor = Sensor::new();
            sensor.fail = (number, Bus);
            assert_eq!(measure(&mut sensor), Err(Error::Bus(Bus)));
            assert_eq!(sensor.transfers, number);
            sensor.fail.0 = u32::MAX;
            sensor.pass(100);
            sensor.target.1 = 77;
            assert_eq!(measure(&mut sensor).unwrap().millimeters, 77);
        }
    }

    #[test]
    fn another_device_is_not_asked_to_measure() {
        let mut sensor = Sensor::new();
        sensor.registers[0xC0] = 0x55;
        assert_eq!(measure(&mut sensor), Err(Error::WrongModel(0x55)));
        assert_eq!(sensor.transfers, 1);
    }

    #[test]
    fn a_sensor_that_never_finishes_has_a_time_limit() {
        let mut sensor = Sensor::new();
        sensor.takes_ms = u32::MAX;
        assert_eq!(measure(&mut sensor), Err(Error::Timeout));
        assert_eq!(sensor.waited_ms, 500);
    }

    #[test]
    fn a_result_that_does_not_go_away_is_an_error() {
        let mut sensor = Sensor::new();
        sensor.registers[0x13] = 4;
        sensor.keeps_report = true;
        assert_eq!(measure(&mut sensor), Err(Error::NotReady));
        assert_eq!(sensor.waited_ms, 0);
    }
}
