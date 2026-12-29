//! STEP/DIR driver with optional active-low enable and fault.
#![no_std]
#![forbid(unsafe_code)]
pub type Controller<O, I> = auris_controller_io::StepDir<O, I, false, 0>;
