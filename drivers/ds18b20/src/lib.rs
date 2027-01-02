//! The temperature sensor DS18B20 on a 1-Wire bus. Uses no heap, and 9 bytes for an answer.
//!
//! With a clock, it provides `sensor.temperature.v1`: see [`Ds18b20::with_clock`].
//!
//! Source: the datasheet of the DS18B20 from Analog Devices (formerly Maxim), revision 6: the
//! commands, the memory map, the longest time of a measurement and the format of the temperature.
//!
//! # A sensor that lost its power
//! After power-on, the sensor holds 85 degrees until it has measured. If it restarts in the middle of
//! a measurement, that would look like a real 85 degrees. So this driver writes two bytes that the
//! sensor keeps for alarms, and looks whether they are still there. They are lost with the power. The
//! driver never stores them for good, and it uses no alarms.
#![no_std]
#![forbid(unsafe_code)]

use auris_one_wire::{Address, Bus, checksum};
use embedded_hal::delay::DelayNs;

pub use auris_one_wire::Error as BusError;

mod class;
pub use class::{LIMITS, WithClock};

/// The first byte of the address of every DS18B20.
pub const FAMILY: u8 = 0x28;

const CONVERT: u8 = 0x44;
const WRITE_MEMORY: u8 = 0x4E;
const READ_MEMORY: u8 = 0xBE;
const READ_POWER: u8 = 0xB4;

/// Steps of 1/16 degree. The other bits of this byte are always these.
const FULL_RESOLUTION: u8 = 0x7F;
/// The two bytes for alarms, and the resolution.
const MARK: [u8; 3] = [0x55, 0xAA, FULL_RESOLUTION];

/// A measurement takes at most 750 ms. A third on top is for slow clocks and copies of the part.
const POLL_MS: u32 = 10;
const POLLS: u32 = 100;

/// From -55 to 125 degrees, in sixteenths.
const LOWEST: i16 = -55 * 16;
const HIGHEST: i16 = 125 * 16;

/// What the sensor measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Temperature {
    /// Thousandths of a degree Celsius, from -55,000 to 125,000. The sensor has steps of 62.5, and its
    /// maker promises 500 between -10 and 85 degrees.
    pub millicelsius: i32,
}

/// Why there is no temperature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The bus failed, nobody answered, or the answer arrived damaged. Two sensors that answer at
    /// once look like this too.
    Bus(BusError),
    /// Something answers, but not as a DS18B20 does.
    WrongDevice,
    /// The sensor takes its power from the data line. This driver cannot give it enough. Connect its
    /// power pin.
    NoPower,
    /// It did not finish within a second.
    Timeout,
    /// It lost its power while it measured.
    Restarted,
}

impl From<BusError> for Error {
    fn from(error: BusError) -> Self {
        Self::Bus(error)
    }
}

/// The temperature sensor on a 1-Wire bus.
pub struct Ds18b20<B> {
    bus: B,
    address: Option<Address>,
}

impl<B: Bus> Ds18b20<B> {
    /// For the only device on the bus. Does nothing on the bus yet.
    pub const fn new(bus: B) -> Self {
        Self { bus, address: None }
    }

    /// For the one with this address, beside others. Does nothing on the bus yet.
    pub const fn with_address(bus: B, address: Address) -> Self {
        Self {
            bus,
            address: Some(address),
        }
    }

    /// Measures once, and takes up to 750 ms. Waits a second at most, and whatever the bus needs. It
    /// asks for everything again each time, so a sensor that was plugged in later works at the next
    /// call.
    pub fn measure(&mut self, delay: &mut impl DelayNs) -> Result<Temperature, Error> {
        let raw = self.sixteenths(delay)?;
        if !(LOWEST..=HIGHEST).contains(&raw) {
            return Err(Error::WrongDevice);
        }
        Ok(Temperature {
            millicelsius: millicelsius(raw),
        })
    }

    /// What the sensor says, also if that is beyond what it is made for.
    fn sixteenths(&mut self, delay: &mut impl DelayNs) -> Result<i16, Error> {
        if self.address.is_some_and(|a| a.family() != FAMILY) {
            return Err(Error::WrongDevice);
        }
        self.command(READ_POWER)?;
        if self.bus.exchange(1, 1)? == 0 {
            return Err(Error::NoPower);
        }
        self.command(WRITE_MEMORY)?;
        self.bus.write(&MARK)?;
        self.command(CONVERT)?;
        self.wait(delay)?;

        self.command(READ_MEMORY)?;
        let mut memory = [0; 9];
        self.bus.read(&mut memory)?;
        if memory == [0xFF; 9] {
            // Nobody sent anything.
            return Err(Error::Bus(BusError::NoDevice));
        }
        if checksum(&memory) != 0 {
            return Err(Error::Bus(BusError::Checksum));
        }
        // The sum of nine zeros is right too, but bits of the resolution are always 1.
        if memory[4] & 0x9F != 0x1F {
            return Err(Error::WrongDevice);
        }
        if memory[2..5] != MARK {
            return Err(Error::Restarted);
        }
        let raw = i16::from_le_bytes([memory[0], memory[1]]);
        // The upper five bits are all the sign.
        if !(-2048..2048).contains(&raw) {
            return Err(Error::WrongDevice);
        }
        Ok(raw)
    }

    fn command(&mut self, command: u8) -> Result<(), Error> {
        self.bus.select(self.address.as_ref())?;
        Ok(self.bus.write(&[command])?)
    }

    /// It answers each bit with 0 until it is done.
    fn wait(&mut self, delay: &mut impl DelayNs) -> Result<(), Error> {
        for _ in 0..POLLS {
            delay.delay_ms(POLL_MS);
            if self.bus.exchange(1, 1)? == 1 {
                return Ok(());
            }
        }
        Err(Error::Timeout)
    }
}

/// Downwards for the half that some steps have.
fn millicelsius(sixteenths: i16) -> i32 {
    (i32::from(sixteenths) * 125).div_euclid(2)
}

#[cfg(test)]
mod tests {
    use auris_device::{
        Clock, Error as Common, Quality, check, temperature::v1::TemperatureSensor, wait,
    };
    use auris_one_wire::simulated::{Device, Line};

    use super::*;

    struct Time(u64);
    impl DelayNs for Time {
        fn delay_ns(&mut self, ns: u32) {
            self.0 += u64::from(ns);
        }
    }

    impl Clock for Time {
        fn now(&self) -> auris_device::Time {
            auris_device::Time(self.0 / 1000)
        }
    }

    const fn sensor(serial: u8, raw: i16) -> Device {
        Device::new(FAMILY, [serial, 0, 0, 0, 0, 0], raw)
    }

    fn measure<const N: usize>(line: &mut Line<N>) -> Result<i32, Error> {
        let result = Ds18b20::new(line).measure(&mut Time(0));
        result.map(|t| t.millicelsius)
    }

    /// The line of a test that changes it while the driver has it.
    struct Shared<'a>(&'a core::cell::RefCell<Line<1>>);
    impl Bus for Shared<'_> {
        fn reset(&mut self) -> Result<(), BusError> {
            self.0.borrow_mut().reset()
        }
        fn exchange(&mut self, bits: u8, count: u8) -> Result<u8, BusError> {
            self.0.borrow_mut().exchange(bits, count)
        }
    }

    #[test]
    fn it_is_a_temperature_sensor() {
        let line = core::cell::RefCell::new(Line::new([sensor(1, 0)]));
        let new = || Ds18b20::new(Shared(&line)).with_clock(Time(0));
        check::temperature_sensor(
            new,
            |_, broken| line.borrow_mut().shorted = broken,
            |_, warm| line.borrow_mut().devices[0].raw = (warm.millicelsius * 2 / 125) as i16,
        );
        for (raw, quality) in [
            (-2048, Quality::AtMost),
            (LOWEST - 1, Quality::AtMost),
            (LOWEST, Quality::AtMost),
            (LOWEST + 1, Quality::Good),
            (HIGHEST - 1, Quality::Good),
            (HIGHEST, Quality::AtLeast),
            (HIGHEST + 1, Quality::AtLeast),
            (2047, Quality::AtLeast),
        ] {
            line.borrow_mut().devices[0].raw = raw;
            let found = wait(new().measure_temperature()).unwrap();
            assert_eq!(found.quality, quality, "{raw}");
            assert!((LIMITS.least..=LIMITS.most).contains(&found.value));
        }
        for raw in [-2049, 2048] {
            line.borrow_mut().devices[0].raw = raw;
            let found = wait(new().measure_temperature());
            assert_eq!(found, Err(Common::WrongDevice), "{raw}");
        }
    }

    #[test]
    fn each_error_has_its_common_one() {
        for (error, common) in [
            (Error::Bus(BusError::NoDevice), Common::NoAnswer),
            (Error::Bus(BusError::Checksum), Common::Damaged),
            (Error::Bus(BusError::Shorted), Common::Bus),
            (Error::Bus(BusError::Disturbed), Common::Bus),
            (Error::Bus(BusError::Stuck), Common::Bus),
            (Error::WrongDevice, Common::WrongDevice),
            (Error::NoPower, Common::NoPower),
            (Error::Timeout, Common::Timeout),
            (Error::Restarted, Common::Restarted),
        ] {
            assert_eq!(Common::from(error), common, "{error:?}");
        }
    }

    /// The examples in table 1 of the datasheet, and the step next to 0.
    #[test]
    fn temperatures_of_the_datasheet() {
        for (raw, expected) in [
            (0x07D0u16, 125_000),
            (0x0550, 85_000),
            (0x0191, 25_062),
            (0x00A2, 10_125),
            (0x0008, 500),
            (0x0000, 0),
            (0xFFF8, -500),
            (0xFF5E, -10_125),
            (0xFE6F, -25_063),
            (0xFC90, -55_000),
        ] {
            let mut line = Line::new([sensor(1, raw as i16)]);
            assert_eq!(measure(&mut line), Ok(expected), "{raw:#06x}");
        }
        for raw in [LOWEST - 1, HIGHEST + 1] {
            let mut line = Line::new([sensor(1, raw)]);
            assert_eq!(measure(&mut line), Err(Error::WrongDevice));
        }
    }

    #[test]
    fn waits_until_the_sensor_is_done_and_not_for_ever() {
        for (busy, expected) in [
            (0, Ok(25_000)),
            (74, Ok(25_000)),
            (99, Ok(25_000)),
            (100, Err(Error::Timeout)),
        ] {
            let mut line = Line::new([sensor(1, 400)]);
            line.devices[0].busy = busy;
            let mut time = Time(0);
            let result = Ds18b20::new(&mut line).measure(&mut time);
            assert_eq!(result.map(|t| t.millicelsius), expected);
            assert!(time.0 <= 1_000_000_000);
        }
    }

    #[test]
    fn one_of_several_by_its_address() {
        let devices = [sensor(1, 160), sensor(2, -320)];
        let addresses = devices
            .each_ref()
            .map(|d| Address::new(d.address()).unwrap());
        let mut line = Line::new(devices);
        for (address, expected) in addresses.into_iter().zip([10_000, -20_000]) {
            let mut one = Ds18b20::with_address(&mut line, address);
            assert_eq!(one.measure(&mut Time(0)).unwrap().millicelsius, expected);
        }
        // Both at once: the zeros of either win.
        assert_eq!(measure(&mut line), Err(Error::Bus(BusError::Checksum)));

        let other = Address::new(Device::new(0x10, [1; 6], 0).address()).unwrap();
        let resets = line.resets;
        let mut other = Ds18b20::with_address(&mut line, other);
        assert_eq!(other.measure(&mut Time(0)), Err(Error::WrongDevice));
        assert_eq!(line.resets, resets, "nothing was sent");

        // Its address is on nothing that is there.
        let gone = Address::new(sensor(3, 0).address()).unwrap();
        let mut gone = Ds18b20::with_address(&mut line, gone);
        let result = gone.measure(&mut Time(0));
        assert_eq!(result, Err(Error::Bus(BusError::NoDevice)));
    }

    #[test]
    fn a_missing_shorted_or_weak_sensor_is_an_error() {
        let none = measure(&mut Line::new([]));
        assert_eq!(none, Err(Error::Bus(BusError::NoDevice)));
        let mut line = Line::new([sensor(1, 0)]);
        line.shorted = true;
        assert_eq!(measure(&mut line), Err(Error::Bus(BusError::Shorted)));
        line.shorted = false;
        line.devices[0].powered = false;
        assert_eq!(measure(&mut line), Err(Error::NoPower));
        line.devices[0].powered = true;
        assert_eq!(measure(&mut line), Ok(0));
    }

    /// The sensor restarts in the wait, and then holds 85 degrees.
    #[test]
    fn a_sensor_that_restarts_gives_no_85_degrees() {
        struct Restarts<'a>(&'a core::cell::RefCell<Line<1>>);
        impl DelayNs for Restarts<'_> {
            fn delay_ns(&mut self, _: u32) {
                self.0.borrow_mut().devices[0].restart();
            }
        }
        let line = core::cell::RefCell::new(Line::new([sensor(1, 400)]));
        let mut sensor = Ds18b20::new(Shared(&line));
        assert_eq!(sensor.measure(&mut Restarts(&line)), Err(Error::Restarted));
        assert_eq!(sensor.measure(&mut Time(0)).unwrap().millicelsius, 25_000);
    }

    /// Whichever bit of the whole talk arrives wrong, there is an error or the right temperature.
    #[test]
    fn no_wrong_bit_gives_a_wrong_temperature() {
        let mut line = Line::new([sensor(1, 0x0191)]);
        assert_eq!(measure(&mut line), Ok(25_062));
        let bits = line.slots;
        assert!(bits > 100);
        let mut errors = 0;
        for flip in 1..=bits {
            let mut line = Line::new([sensor(1, 0x0191)]);
            line.flip = flip;
            match measure(&mut line) {
                Ok(found) => assert_eq!(found, 25_062, "bit {flip}"),
                Err(_) => errors += 1,
            }
            assert_eq!(measure(&mut line), Ok(25_062), "after bit {flip}");
        }
        assert!(errors >= bits - 2, "{errors} of {bits}");
    }

    /// Nine zeros have the right checksum.
    #[test]
    fn a_line_that_goes_low_later_is_no_0_degrees() {
        struct Low(Line<1>);
        impl Bus for Low {
            fn reset(&mut self) -> Result<(), BusError> {
                self.0.reset()
            }
            fn exchange(&mut self, bits: u8, count: u8) -> Result<u8, BusError> {
                self.0.exchange(bits, count)
            }
            fn read(&mut self, bytes: &mut [u8]) -> Result<(), BusError> {
                bytes.fill(0);
                Ok(())
            }
        }
        let mut sensor = Ds18b20::new(Low(Line::new([sensor(1, 0)])));
        assert_eq!(sensor.measure(&mut Time(0)), Err(Error::WrongDevice));
    }
}
