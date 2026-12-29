//! DRV8825 STEP/DIR with nFAULT. Optional MODE0, MODE1, MODE2. Up to 1/32 steps.
#![no_std]
#![forbid(unsafe_code)]
pub type Controller<O, I> = auris_controller_io::StepDir<O, I, false, 32>;
