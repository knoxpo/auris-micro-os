//! One TB6612FNG channel. PWM low applies short braking, STBY low disables.
#![no_std]
#![forbid(unsafe_code)]
pub type Controller<O, P, I> = auris_controller_io::Bridge<O, P, I, true>;
