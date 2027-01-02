//! With a simulated sensor, and the C code compiled for this computer.

use core::{cell::RefCell, mem::offset_of, ptr::null_mut};

use auris_device::{
    Clock, Error as Common, Quality, Time, check, climate::v1::ClimateSensor,
    humidity::v1::HumiditySensor, temperature::v1::TemperatureSensor, wait,
};
use embedded_hal::i2c::{
    ErrorKind::{self, *},
    ErrorType, NoAcknowledgeSource, Operation,
};

use super::*;

const NOBODY: ErrorKind = NoAcknowledge(NoAcknowledgeSource::Address);

/// A bus with a sensor, and its clock.
struct Sensor {
    address: u8,
    /// What it measures next, as it sends it.
    temperature: u16,
    humidity: u16,
    /// Milliseconds until the running measurement is done.
    left: Option<u32>,
    /// Turns these bits of the answer around.
    damage: [u8; 6],
    /// The error of transfer number `fail.0`, and of all after it.
    fail: (u32, ErrorKind),
    transfers: u32,
    waited_ms: u32,
}

impl Sensor {
    fn new() -> Self {
        Self {
            address: ADDRESS,
            temperature: 0,
            humidity: 0,
            left: None,
            damage: [0; 6],
            fail: (u32::MAX, Other),
            transfers: 0,
            waited_ms: 0,
        }
    }

    fn measure(self) -> (Self, Result<Reading, Error<ErrorKind>>) {
        let address = self.address;
        self.measure_at(address)
    }

    fn measure_at(self, address: u8) -> (Self, Result<Reading, Error<ErrorKind>>) {
        let cell = RefCell::new(self);
        let result = Sht3x::new(Shared(&cell), address).measure(&mut Shared(&cell));
        (cell.into_inner(), result)
    }
}

/// The remainder of a long division, unlike the C code, which goes byte by byte. The start value 0xFF
/// turns the first eight bits around.
fn checksum(bytes: [u8; 2]) -> u8 {
    let mut rest = u32::from(u16::from_be_bytes(bytes) ^ 0xFF00) << 8;
    for bit in (8..24).rev() {
        if rest >> bit & 1 == 1 {
            rest ^= 0x131 << (bit - 8);
        }
    }
    rest as u8
}

#[derive(Clone, Copy)]
struct Shared<'a>(&'a RefCell<Sensor>);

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
        if address != sensor.address {
            return Err(NOBODY);
        }
        match all {
            [Operation::Write([0x24, 0x00])] => sensor.left = Some(15),
            // Until it is done, the sensor does not answer.
            [Operation::Read(to)] if sensor.left == Some(0) => {
                sensor.left = None;
                let [t, h] = [sensor.temperature, sensor.humidity].map(u16::to_be_bytes);
                let answer = [t[0], t[1], checksum(t), h[0], h[1], checksum(h)];
                assert_eq!(to.len(), 6);
                for (i, byte) in to.iter_mut().enumerate() {
                    *byte = answer[i] ^ sensor.damage[i];
                }
            }
            [Operation::Read(_)] => return Err(NOBODY),
            _ => panic!("unexpected transfer"),
        }
        Ok(())
    }
}

impl DelayNs for Shared<'_> {
    fn delay_ns(&mut self, ns: u32) {
        assert_eq!(ns % 1_000_000, 0);
        let mut sensor = self.0.borrow_mut();
        let ms = ns / 1_000_000;
        sensor.waited_ms += ms;
        sensor.left = sensor.left.map(|left| left.saturating_sub(ms));
    }
}

impl Clock for Shared<'_> {
    fn now(&self) -> Time {
        Time(u64::from(self.0.borrow().waited_ms) * 1000)
    }
}

#[test]
fn it_is_each_of_its_kinds_of_sensor() {
    let cell = RefCell::new(Sensor::new());
    let new = || Sht3x::new(Shared(&cell), ADDRESS).with_clock(Shared(&cell));
    let broken = |_: &mut _, broken: bool| {
        cell.borrow_mut().fail.0 = if broken { 0 } else { u32::MAX };
    };
    let warm = |celsius: i32| {
        cell.borrow_mut().temperature = ((celsius + 45_000) as u64 * 65535 / 175_000) as u16;
    };
    let humid = |percent: u32| {
        cell.borrow_mut().humidity = (u64::from(percent) * 65535 / 100_000) as u16;
    };
    check::temperature_sensor(new, broken, |_, t| warm(t.millicelsius));
    check::humidity_sensor(new, broken, |_, h| humid(h.millipercent));
    check::climate_sensor(new, broken, |_, t, h| {
        warm(t.millicelsius);
        humid(h.millipercent);
    });
    for (raw, quality) in [
        (0, Quality::AtMost),
        (1, Quality::Good),
        (u16::MAX - 1, Quality::Good),
        (u16::MAX, Quality::AtLeast),
    ] {
        let mut sensor = new();
        cell.borrow_mut().temperature = raw;
        cell.borrow_mut().humidity = raw;
        let both = wait(sensor.measure_climate()).unwrap();
        assert_eq!(both.temperature.quality, quality);
        assert_eq!(both.humidity.quality, Quality::Good);
        assert_eq!(wait(sensor.measure_temperature()).unwrap().quality, quality);
        // Air can be as dry and as humid as that.
        let humidity = wait(sensor.measure_humidity()).unwrap();
        assert_eq!(humidity.quality, Quality::Good);
    }
}

#[test]
fn each_error_has_its_common_one() {
    for (error, common) in [
        (Error::Bus(NOBODY), Common::NoAnswer),
        (Error::Bus(ArbitrationLoss), Common::Bus),
        (Error::Checksum, Common::Damaged),
        (Error::WrongAddress(1), Common::Unsupported),
        (Error::Driver(4), Common::Fault),
    ] {
        assert_eq!(Common::from(error), common, "{error:?}");
    }
}

#[test]
fn the_checksum_of_the_datasheet() {
    assert_eq!(checksum([0xBE, 0xEF]), 0x92);
}

/// All that a sensor can send, against the formulas of the datasheet with large numbers.
#[test]
fn every_answer_becomes_the_right_numbers() {
    let mut sensor = Sensor::new();
    for raw in 0..=u16::MAX {
        // Another number for the humidity, so that they cannot be mixed up.
        (sensor.temperature, sensor.humidity) = (raw, !raw);
        let (after, result) = sensor.measure();
        sensor = after;
        let scaled = |all: u64, raw: u16| (all * u64::from(raw) + 32767) / 65535;
        let expected = Reading {
            millicelsius: scaled(175_000, raw) as i32 - 45_000,
            millipercent: scaled(100_000, !raw) as u32,
        };
        assert_eq!(result, Ok(expected), "{raw}");
    }
    assert_eq!((sensor.transfers, sensor.waited_ms), (2 << 16, 16 << 16));
}

#[test]
fn both_addresses_work_and_no_other_reaches_the_bus() {
    for address in 0..=u8::MAX {
        let mut sensor = Sensor::new();
        sensor.address = address;
        let (sensor, result) = sensor.measure();
        if matches!(address, ADDRESS | OTHER_ADDRESS) {
            assert!(result.is_ok());
        } else {
            assert_eq!(result, Err(Error::WrongAddress(address)));
            assert_eq!(sensor.transfers, 0);
        }
    }
    let (_, result) = Sensor::new().measure_at(OTHER_ADDRESS);
    assert_eq!(result, Err(Error::Bus(NOBODY)));
}

#[test]
fn any_damaged_bit_is_an_error_and_never_a_number() {
    for bit in 0..48 {
        let mut sensor = Sensor::new();
        (sensor.temperature, sensor.humidity) = (0x6666, 0x8000);
        sensor.damage[bit / 8] = 1 << (bit % 8);
        let (mut sensor, result) = sensor.measure();
        assert_eq!(result, Err(Error::Checksum), "{bit}");
        sensor.damage = [0; 6];
        assert!(sensor.measure().1.is_ok());
    }
}

#[test]
fn a_failure_of_any_transfer_ends_it_and_the_next_call_works() {
    for error in [NOBODY, Bus, ArbitrationLoss, Other] {
        for number in 1..=2 {
            let mut sensor = Sensor::new();
            sensor.fail = (number, error);
            let (mut sensor, result) = sensor.measure();
            assert_eq!(result, Err(Error::Bus(error)));
            assert_eq!(sensor.transfers, number);
            sensor.fail.0 = u32::MAX;
            assert!(sensor.measure().1.is_ok());
        }
    }
}

// The border itself, from both sides.

#[test]
fn the_c_code_checks_every_pointer_and_size() {
    let sensor = RefCell::new(Sensor::new());
    let (mut bus, mut delay) = (Shared(&sensor), Shared(&sensor));
    let mut caller = caller(&mut bus, &mut delay);
    let mut reading = c::Reading::default();
    let (port_size, reading_size) = (size_of::<c::Port>() as u32, size_of::<c::Reading>() as u32);
    // One change to a right call.
    let mut call = |change: fn(&mut c::Port, &mut [u32; 2], &mut [bool; 2])| {
        let mut port = caller.port();
        let mut sizes = [port_size, reading_size];
        let mut there = [true; 2];
        change(&mut port, &mut sizes, &mut there);
        let port = if there[0] {
            &raw const port
        } else {
            null_mut()
        };
        let to = if there[1] {
            &raw mut reading
        } else {
            null_mut()
        };
        // SAFETY: right, or null, or with a size that the C code refuses.
        unsafe { c::sht3x_measure(port, sizes[0], ADDRESS, to, sizes[1]) }
    };
    for change in [
        (|_, _, there| there[0] = false) as fn(&mut c::Port, &mut [u32; 2], &mut [bool; 2]),
        |_, _, there| there[1] = false,
        |_, sizes, _| sizes[0] -= 1,
        |_, sizes, _| sizes[0] = 0,
        |_, sizes, _| sizes[1] += 1,
        |_, sizes, _| sizes[1] = u32::MAX,
        |port, _, _| port.write = None,
        |port, _, _| port.read = None,
        |port, _, _| port.wait_ms = None,
    ] {
        assert_eq!(call(change), 4);
    }
    assert_eq!(sensor.borrow().transfers, 0);
    assert_eq!(call(|_, _, _| {}), c::OK);
    // A handle that is null comes back to the adapter, which refuses it.
    assert_eq!(call(|port, _, _| port.handle = null_mut()), c::BUS);
    assert_eq!(reading.temperature, -45_000);
}

#[test]
fn a_failed_call_leaves_the_reading_alone() {
    let mut sensor = Sensor::new();
    sensor.damage[5] = 1;
    let sensor = RefCell::new(sensor);
    let (mut bus, mut delay) = (Shared(&sensor), Shared(&sensor));
    let mut caller = caller(&mut bus, &mut delay);
    let port = caller.port();
    let old = || c::Reading {
        temperature: 7,
        humidity: 8,
    };
    let mut reading = old();
    let sizes = (size_of::<c::Port>() as u32, size_of::<c::Reading>() as u32);
    // SAFETY: as in `measure`.
    let status =
        unsafe { c::sht3x_measure(&raw const port, sizes.0, ADDRESS, &raw mut reading, sizes.1) };
    assert_eq!((status, reading), (c::CHECKSUM, old()));
}

type Simulated<'a, 'b> = Caller<'a, Shared<'b>, Shared<'b>>;

fn caller<'a, 'b>(bus: &'a mut Shared<'b>, delay: &'a mut Shared<'b>) -> Simulated<'a, 'b> {
    Caller {
        bus,
        delay,
        address: ADDRESS,
        error: None,
        broken: false,
    }
}

#[test]
fn the_adapter_checks_every_pointer_and_length() {
    let sensor = RefCell::new(Sensor::new());
    let mut bytes = [0; 8];
    let good = (&raw mut bytes).cast::<u8>();
    for (address, at, length) in [
        (ADDRESS, null_mut(), 2),
        (ADDRESS, good, 0),
        (ADDRESS, good, 7),
        (ADDRESS, good, u32::MAX),
        (OTHER_ADDRESS, good, 2),
    ] {
        for is_read in [false, true] {
            let (mut bus, mut delay) = (Shared(&sensor), Shared(&sensor));
            let mut caller = caller(&mut bus, &mut delay);
            let handle = caller.port().handle;
            // SAFETY: the handle is right, and the rest is refused before it is used.
            let status = unsafe {
                if is_read {
                    Simulated::read(handle, address, at, length)
                } else {
                    Simulated::write(handle, address, at, length)
                }
            };
            assert_eq!(status, c::BUS);
            assert!(caller.broken && caller.error.is_none());
        }
    }
    assert_eq!(sensor.borrow().transfers, 0);
    // SAFETY: null is refused.
    unsafe {
        assert_eq!(Simulated::read(null_mut(), ADDRESS, good, 1), c::BUS);
        assert_eq!(Simulated::write(null_mut(), ADDRESS, good, 1), c::BUS);
        Simulated::wait_ms(null_mut(), 1);
    }
}

/// The C code checks the sizes in each call. This is about the order.
#[test]
fn the_types_are_those_of_the_header() {
    let word = size_of::<*const ()>();
    assert_eq!(size_of::<c::Port>(), 4 * word);
    let offsets = [
        offset_of!(c::Port, handle),
        offset_of!(c::Port, write),
        offset_of!(c::Port, read),
        offset_of!(c::Port, wait_ms),
    ];
    assert_eq!(offsets, [0, word, 2 * word, 3 * word]);
    assert_eq!(size_of::<c::Reading>(), 8);
    assert_eq!(offset_of!(c::Reading, humidity), 4);
    let status = [c::OK, c::BUS, c::CHECKSUM, c::ADDRESS].map(i64::from);
    assert_eq!(status, [0, 1, 2, 3]);
    let header = include_str!("sht3x.h");
    for (name, value) in [
        ("OK", 0),
        ("BUS", 1),
        ("CHECKSUM", 2),
        ("ADDRESS", 3),
        ("ARGUMENT", 4),
    ] {
        extern crate std;
        let line = std::format!("SHT3X_{name} = {value},");
        assert!(header.contains(&line), "{line}");
    }
}
