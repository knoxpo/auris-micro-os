//! An RGB light on three PWM outputs: on or off, with a brightness and a colour. Uses no heap and no
//! buffer.
//!
//! It provides `light.v1`, `light.dim.v1` and `light.color.v1`. A light whose parts share the plus line is
//! on while its pins are low. It needs outputs that are turned around, because the driver does not know the
//! pins.
#![no_std]
#![forbid(unsafe_code)]

use core::marker::PhantomData;

use auris_device::{
    Error,
    light::v1::{Brightness, Color, Dim, Light, Rgb, Wanted},
};
use embedded_hal::pwm::SetDutyCycle;

/// What it is connected to. The light of each colour is the brighter the longer its output is on.
#[derive(Debug)]
pub struct Bind<R, G, B> {
    pub red: R,
    pub green: G,
    pub blue: B,
}

/// It has none.
#[derive(Clone, Copy, Debug)]
pub struct Options {}

/// An RGB light on the PWM outputs `R`, `G` and `B`. `T` is the clock that every driver gets, and this one
/// needs none.
#[derive(Debug)]
pub struct RgbLed<R, G, B, T> {
    outputs: Bind<R, G, B>,
    wanted: Wanted,
    clock: PhantomData<T>,
}

impl<R: SetDutyCycle, G: SetDutyCycle, B: SetDutyCycle, T> RgbLed<R, G, B, T> {
    /// Leaves the outputs as they are.
    pub fn new(bind: Bind<R, G, B>, _clock: T, _options: Options) -> Self {
        Self {
            outputs: bind,
            wanted: Wanted::NEW,
            clock: PhantomData,
        }
    }

    /// One output after the other, so for a moment the light can have a colour in between.
    fn show(&mut self) -> Result<(), Error> {
        let Some(on) = self.wanted.send() else {
            return Ok(());
        };
        let level = if on {
            self.wanted.brightness
        } else {
            Brightness(0)
        };
        let Rgb { red, green, blue } = self.wanted.color;
        set(&mut self.outputs.red, level.of_color(red))?;
        set(&mut self.outputs.green, level.of_color(green))?;
        set(&mut self.outputs.blue, level.of_color(blue))?;
        self.wanted.accepted();
        Ok(())
    }
}

fn set(output: &mut impl SetDutyCycle, level: Brightness) -> Result<(), Error> {
    let duty = level.step_of(output.max_duty_cycle());
    output.set_duty_cycle(duty).map_err(Error::pwm)
}

impl<R: SetDutyCycle, G: SetDutyCycle, B: SetDutyCycle, T> Light for RgbLed<R, G, B, T> {
    async fn turn(&mut self, on: bool) -> Result<(), Error> {
        self.wanted.turn(on);
        self.show()
    }

    fn is_on(&self) -> Option<bool> {
        self.wanted.is_on()
    }
}

impl<R: SetDutyCycle, G: SetDutyCycle, B: SetDutyCycle, T> Dim for RgbLed<R, G, B, T> {
    async fn set_brightness(&mut self, to: Brightness) -> Result<(), Error> {
        self.wanted.brightness = to;
        self.show()
    }

    /// Those of the output that has the fewest.
    fn brightness_steps(&self) -> u16 {
        let Bind { red, green, blue } = &self.outputs;
        let others = green.max_duty_cycle().min(blue.max_duty_cycle());
        red.max_duty_cycle().min(others)
    }
}

impl<R: SetDutyCycle, G: SetDutyCycle, B: SetDutyCycle, T> Color for RgbLed<R, G, B, T> {
    async fn set_color(&mut self, to: Rgb) -> Result<(), Error> {
        self.wanted.color = to;
        self.show()
    }
}

#[cfg(test)]
mod tests {
    use auris_device::{check, wait};
    use embedded_hal::pwm::{ErrorKind, ErrorType};

    use super::*;

    /// Keeps its duty. Fails on purpose if `broken`.
    struct Output {
        most: u16,
        duty: u16,
        broken: bool,
    }
    impl ErrorType for Output {
        type Error = ErrorKind;
    }
    impl SetDutyCycle for Output {
        fn max_duty_cycle(&self) -> u16 {
            self.most
        }
        fn set_duty_cycle(&mut self, duty: u16) -> Result<(), ErrorKind> {
            if self.broken {
                return Err(ErrorKind::Other);
            }
            assert!(duty <= self.most);
            self.duty = duty;
            Ok(())
        }
    }
    type Led = RgbLed<Output, Output, Output, ()>;

    /// The outputs are as they were left before a restart.
    fn led(most: [u16; 3], duty: u16) -> Led {
        let [red, green, blue] = most.map(|most| Output {
            most,
            duty: duty.min(most),
            broken: false,
        });
        RgbLed::new(Bind { red, green, blue }, (), Options {})
    }

    fn duties(led: &Led) -> [u16; 3] {
        let Bind { red, green, blue } = &led.outputs;
        [red.duty, green.duty, blue.duty]
    }

    #[test]
    fn it_passes_the_checks_of_its_classes_with_each_output_broken() {
        for most in [[1; 3], [2; 3], [1000; 3], [u16::MAX; 3], [100, 1024, 7]] {
            for duty in [0, u16::MAX] {
                for part in 0..3 {
                    let new = || led(most, duty);
                    let broken = |led: &mut Led, now| {
                        let Bind { red, green, blue } = &mut led.outputs;
                        [red, green, blue][part].broken = now;
                    };
                    let all = |led: &Led| duties(led).map(u32::from);
                    let sum = |led: &Led| all(led).iter().sum();
                    check::light(new, broken, sum);
                    check::dim(new, broken, sum);
                    check::color(new, broken, all);
                }
            }
        }
    }

    #[test]
    fn colour_and_brightness_share_the_period() {
        let mut led = led([1000, 2000, 500], 7);
        assert_eq!(led.brightness_steps(), 500);
        wait(led.set_color(Rgb::new(255, 51, 0))).unwrap();
        wait(led.set_brightness(Brightness::percent(50))).unwrap();
        assert_eq!(duties(&led), [7; 3]);
        wait(led.turn(true)).unwrap();
        assert_eq!(duties(&led), [499, 199, 0]);
        wait(led.set_brightness(Brightness::FULL)).unwrap();
        assert_eq!(duties(&led), [1000, 400, 0]);
        wait(led.turn(false)).unwrap();
        assert_eq!(duties(&led), [0; 3]);
    }

    /// A weak part of a colour stays, so the colour changes as little as the steps allow.
    #[test]
    fn no_part_of_a_colour_gets_lost_in_the_dark() {
        let mut led = led([1000; 3], 0);
        wait(led.set_color(Rgb::new(255, 1, 0))).unwrap();
        wait(led.set_brightness(Brightness(1))).unwrap();
        wait(led.turn(true)).unwrap();
        assert_eq!(duties(&led), [1, 1, 0]);
    }
}
