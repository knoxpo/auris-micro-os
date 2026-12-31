//! A light with a brightness on a PWM output. It provides `light.v1` and `light.dim.v1`.
#![no_std]
#![forbid(unsafe_code)]

use core::marker::PhantomData;

use auris_device::{
    Error,
    light::v1::{Brightness, Dim, Light, Wanted},
};
use embedded_hal::pwm::SetDutyCycle;

/// What it is connected to: one field for each `bind` in Cargo.toml.
#[derive(Debug)]
pub struct Bind<P> {
    /// The board file has its frequency, and turns it around with `active_low`.
    pub output: P,
}

/// What the board file chooses: one field for each option in Cargo.toml. There is none yet.
#[derive(Clone, Copy, Debug)]
pub struct Options {}

/// The light on the output `P`. `T` is the clock that every driver gets, and this one needs none.
#[derive(Debug)]
pub struct {type}<P, T> {
    output: P,
    /// What the program asked for, and whether the light has it.
    wanted: Wanted,
    clock: PhantomData<T>,
}

impl<P: SetDutyCycle, T> {type}<P, T> {
    /// Leaves the output as it is. It cannot fail.
    pub fn new(bind: Bind<P>, _clock: T, _options: Options) -> Self {
        Self {
            output: bind.output,
            wanted: Wanted::NEW,
            clock: PhantomData,
        }
    }

    /// Sends what is wanted, if there is anything to send.
    fn show(&mut self) -> Result<(), Error> {
        let Some(on) = self.wanted.send() else {
            return Ok(());
        };
        // CHANGE: how bright your light is with each part of the period.
        let duty = if on {
            let most = self.output.max_duty_cycle();
            self.wanted.brightness.step_of(most)
        } else {
            0
        };
        self.output.set_duty_cycle(duty).map_err(Error::pwm)?;
        self.wanted.accepted();
        Ok(())
    }
}

impl<P: SetDutyCycle, T> Light for {type}<P, T> {
    async fn turn(&mut self, on: bool) -> Result<(), Error> {
        self.wanted.turn(on);
        self.show()
    }

    fn is_on(&self) -> Option<bool> {
        self.wanted.is_on()
    }
}

impl<P: SetDutyCycle, T> Dim for {type}<P, T> {
    async fn set_brightness(&mut self, to: Brightness) -> Result<(), Error> {
        self.wanted.brightness = to;
        self.show()
    }

    fn brightness_steps(&self) -> u16 {
        self.output.max_duty_cycle()
    }
}

#[cfg(test)]
mod tests;
