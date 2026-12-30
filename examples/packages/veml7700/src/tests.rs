//! All of this is with a simulated sensor. It knows only what the datasheet and the application note say.
extern crate std;

use core::cell::RefCell;
use std::{rc::Rc, vec, vec::Vec};

use auris_device::{check, wait};
use embedded_hal_async::i2c::{
    ErrorKind::{self, *},
    ErrorType, NoAcknowledgeSource, Operation,
};

use super::{Gain::*, *};

const NOBODY: ErrorKind = NoAcknowledge(NoAcknowledgeSource::Address);
const GAINS: [Gain; 4] = [Eighth, Quarter, One, Two];
const TIMES: [u32; 6] = [25, 50, 100, 200, 400, 800];

/// The formula of the application note, in lux.
fn maker(x: f64) -> f64 {
    6.0135e-13 * x.powi(4) - 9.3924e-9 * x.powi(3) + 8.1488e-5 * x * x + 1.0023 * x
}

/// A sensor, the light on it, and the time that passes for it.
struct Sensor {
    config: u16,
    power_saving: u16,
    id: u16,
    /// What `LIGHT` holds. It stays until the next measurement is done.
    data: u16,
    /// Microseconds until the next measurement is done.
    left: u64,
    /// How long a measurement takes, in percent of the exposure.
    takes: u64,
    /// In thousandths of a lux.
    light: u32,
    now_us: u64,
    /// Register and value of each write.
    writes: Vec<(u8, u16)>,
    transfers: usize,
    /// This transfer fails, counted from 1.
    fails: Option<(usize, ErrorKind)>,
    /// Every transfer fails.
    broken: bool,
}

impl Sensor {
    fn lose_power(&mut self) {
        (self.config, self.power_saving, self.data) = (SHUT_DOWN, 0, 0);
    }

    fn exposure_ms(&self) -> u64 {
        match (self.config >> 6) & 0x0F {
            0b1100 => 25,
            0b1000 => 50,
            0b0000 => 100,
            0b0001 => 200,
            0b0010 => 400,
            0b0011 => 800,
            other => panic!("the sensor does not know the time {other:#b}"),
        }
    }

    fn measurement_us(&self) -> u64 {
        // The power saving mode makes it come much later.
        let saving = u64::from(self.power_saving & 1) * 500_000;
        self.exposure_ms() * self.takes * 10 + saving
    }

    /// The counts for this light: the plain factor the other way round, and with the low gains the
    /// maker's formula the other way round too.
    fn count(&self) -> u16 {
        let gain = (self.config >> 11) & 0b11;
        // Lux for each count, from the table of the application note.
        let at_gain_two = 0.0042 * 800.0 / self.exposure_ms() as f64;
        let step = at_gain_two * [2.0, 1.0, 16.0, 8.0][usize::from(gain)];
        let mut lux = f64::from(self.light) / 1000.0;
        if gain >= 0b10 {
            let (mut low, mut high) = (0.0, 30_000.0);
            for _ in 0..60 {
                let middle = (low + high) / 2.0;
                if maker(middle) < lux {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            lux = high;
        }
        (lux / step).round().min(65535.0) as u16
    }

    fn pass(&mut self, mut us: u64) {
        self.now_us += us;
        while self.config & SHUT_DOWN == 0 {
            if us < self.left {
                self.left -= us;
                return;
            }
            us -= self.left;
            self.data = self.count();
            self.left = self.measurement_us();
        }
    }

    fn write(&mut self, register: u8, value: u16) {
        self.writes.push((register, value));
        match register {
            POWER_SAVING => self.power_saving = value,
            CONFIG => {
                let was = self.config;
                self.config = value;
                if value & SHUT_DOWN == 0 {
                    assert!(
                        was == value || was == value | SHUT_DOWN,
                        "gain and time are changed only while the sensor is shut down"
                    );
                    if was & SHUT_DOWN != 0 {
                        self.left = u64::from(WAKE_US) + self.measurement_us();
                    }
                }
            }
            _ => panic!("nothing is written to register {register}"),
        }
    }
}

/// The bus and the clock of the driver are the same thing here.
#[derive(Clone)]
struct Part(Rc<RefCell<Sensor>>);

impl ErrorType for Part {
    type Error = ErrorKind;
}

impl I2c for Part {
    async fn transaction(
        &mut self,
        address: u8,
        all: &mut [Operation<'_>],
    ) -> Result<(), ErrorKind> {
        let mut sensor = self.0.borrow_mut();
        sensor.transfers += 1;
        if let Some((number, error)) = sensor.fails
            && number == sensor.transfers
        {
            return Err(error);
        }
        if sensor.broken || address != 0x10 {
            return Err(NOBODY);
        }
        match all {
            [Operation::Write([register, low, high])] => {
                sensor.write(*register, u16::from_le_bytes([*low, *high]));
            }
            [Operation::Write([register]), Operation::Read(to)] => {
                let value = match *register {
                    CONFIG => sensor.config,
                    LIGHT => sensor.data,
                    ID => sensor.id,
                    _ => panic!("nothing is read from register {register}"),
                };
                to.copy_from_slice(&value.to_le_bytes());
            }
            _ => panic!("the sensor does not know this transfer"),
        }
        Ok(())
    }
}

impl DelayNs for Part {
    async fn delay_ns(&mut self, ns: u32) {
        assert_eq!(ns % 1000, 0);
        self.0.borrow_mut().pass(u64::from(ns / 1000));
    }
}

impl Clock for Part {
    fn now(&self) -> Time {
        Time(self.0.borrow().now_us)
    }
}

type Driver = Veml7700<Part, Part>;

/// A driver with its own sensor, in 500 lx. The sensor is as slow as the maker allows.
fn with(options: Options) -> (Driver, Part) {
    let part = Part(Rc::new(RefCell::new(Sensor {
        config: SHUT_DOWN,
        power_saving: 0,
        id: 0xC481,
        data: 0,
        left: 0,
        takes: 130,
        light: 500_000,
        now_us: 0,
        writes: vec![],
        transfers: 0,
        fails: None,
        broken: false,
    })));
    let bind = Bind { bus: part.clone() };
    (Veml7700::new(bind, part.clone(), options), part)
}

fn options(gain: Gain, exposure_ms: u32) -> Options {
    Options {
        address: 0x10,
        gain,
        exposure_ms,
    }
}

fn driver(gain: Gain, exposure_ms: u32) -> (Driver, Part) {
    with(options(gain, exposure_ms))
}

/// Within 1 %.
#[track_caller]
fn about(found: Result<Reading<Illuminance>, Error>, millilux: u32) {
    let found = found.unwrap().value.millilux;
    assert!(
        found.abs_diff(millilux) <= millilux / 100,
        "{found} instead of {millilux}"
    );
}

#[test]
fn it_passes_the_checks_of_its_classes() {
    // Only those settings that reach the 300 lx of the checks.
    let low = [Eighth, Quarter]
        .into_iter()
        .flat_map(|gain| TIMES.map(|ms| (gain, ms)));
    for (gain, ms) in low.chain([(One, 100), (One, 800), (Two, 25), (Two, 100)]) {
        let new = || driver(gain, ms).0;
        let broken = |d: &mut Driver, now| d.bus.0.borrow_mut().broken = now;
        let light = |d: &mut Driver, l: Illuminance| d.bus.0.borrow_mut().light = l.millilux;
        check::light_sensor(new, broken, light);
        check::continuous_light(new, broken, light);
    }
}

#[test]
fn each_count_is_what_the_table_of_the_application_note_says() {
    // Lux for each count in ten-thousandths, and the most in lux, at gain two, one, quarter and eighth.
    for (ms, steps, most) in [
        (800, [42, 84, 336, 672], [275, 550, 2202, 4404]),
        (400, [84, 168, 672, 1344], [550, 1101, 4404, 8808]),
        (200, [168, 336, 1344, 2688], [1101, 2202, 8808, 17_616]),
        (100, [336, 672, 2688, 5376], [2202, 4404, 17_616, 35_232]),
        (50, [672, 1344, 5376, 10_752], [4404, 8808, 35_232, 70_463]),
        (
            25,
            [1344, 2688, 10_752, 21_504],
            [8808, 17_616, 70_463, 140_926],
        ),
    ] {
        for (i, gain) in [Two, One, Quarter, Eighth].into_iter().enumerate() {
            let options = options(gain, ms);
            // The plain value, without the formula.
            let plain = |count: u16| u64::from(count) * steps[i] / 10;
            for count in [1, 1000, u16::MAX] {
                let millilux = u64::from(options.millilux(count));
                let expected = match gain {
                    Eighth | Quarter => u64::from(corrected(plain(count) as u32)),
                    _ => plain(count),
                };
                assert_eq!(millilux, expected, "{gain:?} {ms} {count}");
            }
            assert!((plain(u16::MAX) / 1000).abs_diff(most[i]) <= 1);
        }
    }
}

#[test]
fn bright_light_is_corrected_as_the_maker_says() {
    // The example of the application note: 5581 counts are 1500 lx, and corrected 1658 lx.
    assert_eq!(options(Quarter, 100).millilux(5581) / 1000, 1658);
    assert_eq!(corrected(10_000_000) / 1000, 14_792);
    let (mut last, mut worst) = (0, 0f64);
    for x in (0..=30_000_000).step_by(997) {
        let y = corrected(x);
        assert!(y >= last, "more light, smaller value at {x}");
        last = y;
        if x > 10_000 {
            let maker = maker(f64::from(x) / 1000.0) * 1000.0;
            worst = worst.max((f64::from(y) / maker - 1.0).abs());
        }
    }
    assert!(worst < 0.0002, "{worst}");
    assert!(last > MOST);
    assert_eq!(corrected(u32::MAX), corrected(30_000_000));
}

#[test]
fn darkness_the_end_of_the_range_and_doubt_are_said() {
    // Gain, time, counts, then millilux and quality.
    for (gain, ms, count, found) in [
        (Eighth, 100, 0, (1_615, Quality::AtMost)),
        (Eighth, 100, 3, (1_615, Quality::AtMost)),
        (Eighth, 100, 4, (2_155, Quality::Good)),
        (Two, 800, 0, (12, Quality::AtMost)),
        (Two, 800, 4, (16, Quality::Good)),
        // The maker gives no formula for the two high gains.
        (One, 100, 14_880, (999_936, Quality::Good)),
        (One, 100, 14_881, (1_000_003, Quality::Uncertain)),
        (One, 100, 65_535, (4_403_952, Quality::AtLeast)),
        (Two, 800, 65_535, (275_247, Quality::AtLeast)),
        // The formula holds up to around 100,000 lx.
        (Eighth, 25, 40_000, (100_000_000, Quality::AtLeast)),
        (Eighth, 25, 65_535, (100_000_000, Quality::AtLeast)),
        // With the low gains, a value above 1,000 lx is good.
        (Eighth, 100, 10_000, (corrected(5_376_000), Quality::Good)),
    ] {
        let (driver, _) = driver(gain, ms);
        let reading = driver.options.reading(count, Time(0));
        assert_eq!(
            (reading.value.millilux, reading.quality),
            found,
            "{gain:?} {ms} {count}"
        );
    }
}

#[test]
fn the_limits_fit_the_settings() {
    for gain in GAINS {
        for ms in TIMES {
            let limits = driver(gain, ms).0.light_limits();
            let options = options(gain, ms);
            assert_eq!(limits.finest.millilux, options.millilux(1));
            assert_eq!(limits.most.millilux, options.millilux(u16::MAX).min(MOST));
            assert_eq!(limits.usual_ms, (ms * 1300 + 2500).div_ceil(1000));
        }
    }
}

#[test]
fn a_single_measurement_wakes_the_sensor_and_shuts_it_down_again() {
    for (gain, ms, config) in [
        (Eighth, 100, 0x1000),
        (Quarter, 200, 0x1840),
        (One, 25, 0x0300),
        (Two, 800, 0x08C0),
        (One, 50, 0x0200),
        (One, 400, 0x0080),
    ] {
        let (mut driver, part) = driver(gain, ms);
        part.0.borrow_mut().light = 100_000;
        let found = wait(driver.measure_light()).unwrap();
        assert_eq!(found.at, Time(u64::from(ms) * 1300 + 2500));
        assert_eq!(
            part.0.borrow().writes,
            [
                (POWER_SAVING, 0),
                (CONFIG, config | 1),
                (CONFIG, config),
                (CONFIG, config | 1)
            ]
        );
    }
}

#[test]
fn it_waits_long_enough_for_a_slow_sensor() {
    let (mut driver, part) = driver(Eighth, 800);
    about(wait(driver.measure_light()), 500_000);
    part.0.borrow_mut().light = 20_000;
    about(wait(driver.measure_light()), 20_000);
    wait(driver.start_light()).unwrap();
    about(wait(driver.next_light()), 20_000);
    part.0.borrow_mut().light = 900_000;
    // The one that was running can still be of the old light.
    wait(driver.next_light()).unwrap();
    about(wait(driver.next_light()), 900_000);
}

#[test]
fn a_continuous_measurement_waits_a_whole_one_between_values() {
    let (mut driver, part) = driver(Eighth, 100);
    wait(driver.start_light()).unwrap();
    assert_eq!(part.0.borrow().now_us, 0, "start_light does not wait");
    assert_eq!(wait(driver.next_light()).unwrap().at, Time(132_500));
    assert_eq!(wait(driver.next_light()).unwrap().at, Time(262_500));
    // A program that comes late does not wait again.
    part.0.borrow_mut().pass(1_000_000);
    assert_eq!(wait(driver.next_light()).unwrap().at, Time(1_262_500));
    wait(driver.stop_light()).unwrap();
    assert_eq!(part.0.borrow().config, 0x1001);
}

#[test]
fn a_power_saving_mode_from_before_is_turned_off() {
    let (mut driver, part) = driver(Eighth, 100);
    part.0.borrow_mut().power_saving = 0b111;
    about(wait(driver.measure_light()), 500_000);
}

#[test]
fn a_loss_of_power_is_noticed() {
    let (mut driver, part) = driver(Eighth, 100);
    wait(driver.start_light()).unwrap();
    wait(driver.next_light()).unwrap();
    part.0.borrow_mut().lose_power();
    assert_eq!(wait(driver.next_light()), Err(Error::Restarted));
    about(wait(driver.next_light()), 500_000);
    wait(driver.stop_light()).unwrap();

    // In the middle of a single measurement.
    let (mut driver, part) = self::driver(Eighth, 100);
    let bind = Bind { bus: part.clone() };
    let mut sleepy = Veml7700::new(bind, Lost(part), options(Eighth, 100));
    assert_eq!(wait(sleepy.measure_light()), Err(Error::Restarted));
    about(wait(driver.measure_light()), 500_000);
}

/// A clock during whose wait the sensor loses its power.
struct Lost(Part);

impl DelayNs for Lost {
    async fn delay_ns(&mut self, ns: u32) {
        self.0.delay_ns(ns).await;
        self.0.0.borrow_mut().lose_power();
    }
}

impl Clock for Lost {
    fn now(&self) -> Time {
        self.0.now()
    }
}

#[test]
fn another_part_at_the_address_is_noticed_and_gets_nothing() {
    for id in [0x0000, 0xFFFF, 0xC480, 0x81C4] {
        let (mut driver, part) = driver(Eighth, 100);
        part.0.borrow_mut().id = id;
        assert_eq!(wait(driver.measure_light()), Err(Error::WrongDevice));
        assert_eq!(wait(driver.start_light()), Err(Error::WrongDevice));
        assert_eq!(wait(driver.next_light()), Err(Error::WrongDevice));
        assert_eq!(wait(driver.stop_light()), Err(Error::WrongDevice));
        assert!(part.0.borrow().writes.is_empty());
    }
}

#[test]
fn settings_that_the_sensor_cannot_have_are_refused_before_the_bus() {
    for bad in [
        Options {
            address: 0x23,
            ..options(Eighth, 100)
        },
        options(Eighth, 0),
        options(Eighth, 150),
        options(Two, u32::MAX),
    ] {
        let (mut driver, part) = with(bad);
        driver.light_limits();
        assert_eq!(wait(driver.measure_light()), Err(Error::Unsupported));
        assert_eq!(wait(driver.start_light()), Err(Error::Unsupported));
        assert_eq!(wait(driver.next_light()), Err(Error::Unsupported));
        assert_eq!(wait(driver.stop_light()), Err(Error::Unsupported));
        assert_eq!(part.0.borrow().transfers, 0);
    }
}

#[test]
fn each_failed_transfer_is_reported_and_the_next_call_works() {
    for (error, said) in [
        (NOBODY, Error::NoAnswer),
        (Bus, Error::Bus),
        (Other, Error::Bus),
    ] {
        for number in 1..=7 {
            let (mut driver, part) = driver(Eighth, 100);
            part.0.borrow_mut().fails = Some((number, error));
            assert_eq!(wait(driver.measure_light()), Err(said), "{number}");
            assert_eq!(part.0.borrow().transfers, number);
            about(wait(driver.measure_light()), 500_000);
        }
    }
}

#[test]
fn after_a_failed_read_the_next_call_sets_the_sensor_up_again() {
    let (mut driver, part) = driver(Eighth, 100);
    wait(driver.start_light()).unwrap();
    wait(driver.next_light()).unwrap();
    let next = part.0.borrow().transfers + 1;
    part.0.borrow_mut().fails = Some((next, NOBODY));
    assert_eq!(wait(driver.next_light()), Err(Error::NoAnswer));
    let writes = part.0.borrow().writes.len();
    about(wait(driver.next_light()), 500_000);
    assert_eq!(part.0.borrow().writes.len(), writes + 3);
}
