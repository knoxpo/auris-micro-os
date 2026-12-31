//! A light on a pin. It provides `light.v1`.
#![no_std]
#![forbid(unsafe_code)]

use core::marker::PhantomData;

use auris_device::{Error, light::v1::Light};
use embedded_hal::digital::OutputPin;

/// What it is connected to: one field for each `bind` in Cargo.toml.
#[derive(Debug)]
pub struct Bind<P> {
    pub output: P,
}

/// What the board file chooses: one field for each option in Cargo.toml.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// On means low.
    pub inverted: bool,
}

/// The light on the pin `P`. `T` is the clock that every driver gets, and this one needs none.
#[derive(Debug)]
pub struct {type}<P, T> {
    output: P,
    options: Options,
    /// What the last call did. None before the first one and after an error.
    on: Option<bool>,
    clock: PhantomData<T>,
}

impl<P: OutputPin, T> {type}<P, T> {
    /// Leaves the pin as it is. It cannot fail.
    pub fn new(bind: Bind<P>, _clock: T, options: Options) -> Self {
        Self {
            output: bind.output,
            options,
            on: None,
            clock: PhantomData,
        }
    }
}

impl<P: OutputPin, T> Light for {type}<P, T> {
    // CHANGE: what your light needs to go on and off.
    async fn turn(&mut self, on: bool) -> Result<(), Error> {
        self.on = None;
        let level = on != self.options.inverted;
        self.output.set_state(level.into()).map_err(Error::pin)?;
        self.on = Some(on);
        Ok(())
    }

    fn is_on(&self) -> Option<bool> {
        self.on
    }
}

#[cfg(test)]
mod tests;
