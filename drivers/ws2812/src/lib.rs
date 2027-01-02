//! A strip of WS2812 or WS2812B LEDs, each with a red, a green and a blue part. It takes 3 bytes of RAM for
//! each LED, and no heap.
//!
//! It provides `light.strip.v1`. Each write sends the whole strip, because an LED passes on only what comes
//! after its own three bytes. The strip has a chip of its own in each LED, so it goes on showing the last
//! colours after a restart or a panic, until it is written again.
//!
//! Source: the datasheets of Worldsemi. The one of the WS2812B-V5 (version 5.0 of 2019) wants the line low for
//! 580 ns to 1 us after a 1, and the one of January 2016 for 250 to 550 ns. No time is right for both, so the
//! option `timing` says which one it is. Both send green, red and blue, the highest bit first.
#![no_std]
#![forbid(unsafe_code)]

use core::{marker::PhantomData, ops::RangeInclusive};

use auris_device::{
    Error,
    bit_output::{BitFormat, BitOutput, BitShape},
    light::v1::{Lights, Rgb},
};

/// What it is connected to.
#[derive(Debug)]
pub struct Bind<D> {
    pub data: D,
}

/// How it is set up.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub timing: Timing,
}

/// Which datasheet the LEDs follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timing {
    /// The maker changed the times in October 2017.
    Recent,
    Early,
}

impl Timing {
    /// The times of the datasheet.
    fn format(self) -> BitFormat {
        let shape = |high_ns: RangeInclusive<u16>, low_ns: RangeInclusive<u16>| BitShape {
            high_ns,
            low_ns,
        };
        match self {
            Self::Recent => BitFormat {
                zero: shape(220..=380, 580..=1000),
                one: shape(580..=1000, 580..=1000),
                rest_us: 280,
            },
            Self::Early => BitFormat {
                zero: shape(250..=550, 700..=1000),
                one: shape(700..=1000, 250..=550),
                rest_us: 50,
            },
        }
    }
}

/// A strip of `LEDS` LEDs on the output `D`. `T` is the clock that every driver gets, and this one needs none.
#[derive(Debug)]
pub struct Ws2812<D, T, const LEDS: usize> {
    data: D,
    timing: Timing,
    /// Green, red and blue of each LED, as they go on the wire. What the program wants, also after an error.
    wanted: [[u8; 3]; LEDS],
    clock: PhantomData<T>,
}

impl<D: BitOutput, T, const LEDS: usize> Ws2812<D, T, LEDS> {
    /// Sends nothing yet, so the strip goes on with what it shows.
    pub fn new(bind: Bind<D>, _clock: T, options: Options) -> Self {
        Self {
            data: bind.data,
            timing: options.timing,
            wanted: [[0; 3]; LEDS],
            clock: PhantomData,
        }
    }

    async fn show(&mut self) -> Result<(), Error> {
        let bytes = self.wanted.as_flattened();
        self.data.send_bits(bytes, &self.timing.format()).await
    }
}

fn on_the_wire(Rgb { red, green, blue }: Rgb) -> [u8; 3] {
    [green, red, blue]
}

impl<D: BitOutput, T, const LEDS: usize> Lights for Ws2812<D, T, LEDS> {
    type Value = Rgb;

    fn count(&self) -> usize {
        LEDS
    }

    fn steps(&self) -> u16 {
        u8::MAX.into()
    }

    async fn write(&mut self, first: usize, values: &[Rgb]) -> Result<(), Error> {
        let leds = self.wanted.get_mut(first..).ok_or(Error::Unsupported)?;
        let leds = leds.get_mut(..values.len()).ok_or(Error::Unsupported)?;
        for (led, value) in leds.iter_mut().zip(values) {
            *led = on_the_wire(*value);
        }
        self.show().await
    }

    async fn fill(&mut self, value: Rgb) -> Result<(), Error> {
        self.wanted = [on_the_wire(value); LEDS];
        self.show().await
    }
}

#[cfg(test)]
mod tests {
    use auris_device::{check, wait};

    use super::*;

    /// The strip at the end of the wire: each LED takes three bytes and passes on the rest. Fails on purpose
    /// if `broken`.
    struct Wire {
        shown: Vec<[u8; 3]>,
        format: Option<BitFormat>,
        broken: bool,
    }
    impl BitOutput for Wire {
        async fn send_bits(&mut self, bytes: &[u8], format: &BitFormat) -> Result<(), Error> {
            if self.broken {
                return Err(Error::Timeout);
            }
            assert_eq!(bytes.len() % 3, 0);
            for (led, new) in self.shown.iter_mut().zip(bytes.chunks(3)) {
                led.copy_from_slice(new);
            }
            self.format = Some(format.clone());
            Ok(())
        }
    }
    extern crate std;
    use std::{vec, vec::Vec};

    /// A longer strip than the program knows, which shows something from before a restart.
    fn strip<const LEDS: usize>(timing: Timing) -> Ws2812<Wire, (), LEDS> {
        let data = Wire {
            shown: vec![[9; 3]; LEDS + 1],
            format: None,
            broken: false,
        };
        Ws2812::new(Bind { data }, (), Options { timing })
    }

    fn sum(led: [u8; 3]) -> u32 {
        led.iter().map(|&part| u32::from(part)).sum()
    }

    fn passes<const LEDS: usize>() {
        let new = || strip::<LEDS>(Timing::Recent);
        check::lights(
            new,
            |s, now| s.data.broken = now,
            |s, n| sum(s.data.shown[n]),
        );
    }

    #[test]
    fn it_passes_the_checks_of_its_class() {
        passes::<1>();
        passes::<2>();
        passes::<300>();
    }

    #[test]
    fn green_goes_first_and_only_this_strip_changes() {
        let mut strip = strip::<3>(Timing::Recent);
        let colors = [Rgb::new(1, 2, 3), Rgb::new(4, 5, 6)];
        wait(strip.write(1, &colors)).unwrap();
        assert_eq!(strip.data.shown, [[0; 3], [2, 1, 3], [5, 4, 6], [9; 3]]);
        // More than there are, and nothing changes.
        assert_eq!(wait(strip.write(2, &colors)), Err(Error::Unsupported));
        assert_eq!(strip.wanted, [[0; 3], [2, 1, 3], [5, 4, 6]]);
    }

    #[test]
    fn each_strip_gets_the_times_of_its_datasheet() {
        for (timing, one_low_ns, rest_us) in [
            (Timing::Recent, 580..=1000, 280),
            (Timing::Early, 250..=550, 50),
        ] {
            let mut strip = strip::<1>(timing);
            wait(strip.fill(Rgb::WHITE)).unwrap();
            let format = strip.data.format.unwrap();
            assert_eq!((format.one.low_ns, format.rest_us), (one_low_ns, rest_us));
        }
    }
}
