//! A4988 STEP/DIR. Optional MS1, MS2, MS3 in that order. Up to 1/16 steps.
#![no_std]
#![forbid(unsafe_code)]
pub type Controller<O, I> = auris_controller_io::StepDir<O, I, false, 16>;
