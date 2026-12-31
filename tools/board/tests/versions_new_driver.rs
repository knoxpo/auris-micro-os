//! A driver that has both versions of its class, in a program for version 1 and in one for a made-up
//! version 2. Both modules come from a board file, and the compiler gets them as they are.

#[path = "outside/common.rs"]
mod common;
#[path = "outside/pretended.rs"]
mod pretended;
#[path = "outside/versions.rs"]
mod versions;

use auris_device::{
    Clock, Error, Quality, Reading,
    light_sensor::v1::{ContinuousLight, Illuminance, LightLimits, LightSensor},
};
use embedded_hal_async::{delay::DelayNs, i2c::I2c};
use pretended::happened;
pub use pretended::{ThreadCx, device, wiring};
use versions::{NEWER, device as board_file, new_program, old_program};

// The names that the board module uses.
extern crate self as auris;
extern crate self as new_sensor;

const MANIFEST: &str = r#"[package]
name = "new-sensor"
[package.metadata.auris]
schema = 1
kind = "driver"
adi = 2
device = "NewSensor"
provides = ["sensor.light.v1", "sensor.light.v2", "sensor.light.continuous.v1"]
stack_bytes = 0
heap = false
[package.metadata.auris.bind.bus]
type = "i2c"
addresses = [0x23]
"#;

pub struct Bind<B> {
    pub bus: B,
}
pub struct Options {
    pub address: u32,
}
pub struct NewSensor<B, T> {
    bus: B,
    clock: T,
    address: u8,
}

impl<B: I2c, T: DelayNs + Clock> NewSensor<B, T> {
    pub fn new(bind: Bind<B>, clock: T, options: Options) -> Self {
        Self {
            bus: bind.bus,
            clock,
            address: options.address as u8,
        }
    }

    async fn get(&mut self, command: u8) -> Result<Reading<Illuminance>, Error> {
        let mut answer = [0];
        self.bus
            .write_read(self.address, &[command], &mut answer)
            .await
            .map_err(Error::i2c)?;
        self.clock.delay_ms(5).await;
        let value = Illuminance {
            millilux: u32::from(answer[0]) * u32::from(command),
        };
        Ok(Reading::new(value, self.clock.now(), Quality::Good))
    }
}

impl<B: I2c, T: DelayNs + Clock> LightSensor for NewSensor<B, T> {
    fn light_limits(&self) -> LightLimits {
        unimplemented!("no program here asks")
    }
    async fn measure_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        self.get(10).await
    }
}

impl<B: I2c, T: DelayNs + Clock> ContinuousLight for NewSensor<B, T> {
    async fn start_light(&mut self) -> Result<(), Error> {
        Ok(())
    }
    async fn next_light(&mut self) -> Result<Reading<Illuminance>, Error> {
        self.get(20).await
    }
    async fn stop_light(&mut self) -> Result<(), Error> {
        Ok(())
    }
}

impl<B: I2c, T: DelayNs + Clock> device::light_sensor::v2::LightSensor for NewSensor<B, T> {
    async fn measure_light_twice(&mut self) -> Result<[Illuminance; 2], Error> {
        Ok([self.get(11).await?.value, self.get(12).await?.value])
    }
}

mod in_old_program {
    include!("outside/new_driver_old_program.rs");
}
mod in_new_program {
    include!("outside/new_driver_new_program.rs");
}

fn made(class: &str) -> Result<auris_board::Project, String> {
    let packages = [("new_sensor", MANIFEST)];
    common::try_read_with(&NEWER, &board_file("new-sensor", class), &packages)
}

#[test]
fn it_runs_in_a_program_from_before_version_2() {
    let text = include_str!("outside/new_driver_old_program.rs");
    common::same(made("sensor.light.v1"), "new_driver_old_program.rs", text);
    let mut board = in_old_program::Board::take().unwrap();
    assert_eq!(old_program(board.room.in_thread(&ThreadCx)), [10, 20]);
    let once = ["i2c0 0x23 [10]", "waits 5 ms"];
    let next = ["i2c0 0x23 [20]", "waits 5 ms"];
    assert_eq!(happened(), [once, next].concat());
    // The same in an async task, with its own bus and clock.
    assert_eq!(old_program(board.room.in_task()), [10, 20]);
    let once = ["in a task", "i2c0 0x23 [10]", "waits 5 ms in a task"];
    assert_eq!(happened()[..3], once);
    // The part itself, for a program that needs it.
    let part: in_old_program::room::Part = board.room.part_in_thread(&ThreadCx);
    assert_eq!(part.address, 0x23);
    assert!(in_old_program::Board::take().is_none());
}

#[test]
fn it_runs_in_a_program_for_version_2() {
    let text = include_str!("outside/new_driver_new_program.rs");
    common::same(made("sensor.light.v2"), "new_driver_new_program.rs", text);
    let mut board = in_new_program::Board::take().unwrap();
    assert_eq!(new_program(board.room.in_thread(&ThreadCx)), [11, 12, 20]);
    assert_eq!(new_program(board.room.in_task()), [11, 12, 20]);
}
