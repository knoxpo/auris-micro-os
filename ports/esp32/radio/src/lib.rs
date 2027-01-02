//! The Bluetooth LE radio of the ESP32: Espressif's closed library, with everything around it done
//! by Auris. This started as a copy of esp-radio and esp-phy; see `ORIGIN.md`.
//!
//! It is the only package that may bring code from Espressif, and `esp-wifi-sys-esp32` with the
//! closed libraries is all it brings.
//!
//! [`Radio::start`] starts the controller. [`Radio::send`] and [`Radio::receive`] pass whole packets
//! of the Bluetooth host interface (HCI) from a thread. For a host in async tasks, [`Radio`] is a
//! [`Link`](auris_bluetooth::Link). A program uses one of the two ways, not both.
//!
//! What the radio takes, until the next reset:
//! - the 64 KiB of RAM below `0x3FFC0000`, and a heap of 48 KiB in the upper data RAM;
//! - the interrupt lines 5, 7 and 8, all at level 1. They wait while flash is written;
//! - ADC1 and ADC2 while it starts, and ADC2 for good;
//! - the processor's clock: `clock::set` panics from then on;
//! - one thread, with priority [`PRIORITY`].
//!
//! It cannot be switched off, because the kernel cannot end the library's thread from outside. The
//! controller never sleeps.
//!
//! This package brings its own linker script, `auris-radio.x`, into a program.
#![no_std]
// On this computer, only the tests use the parts without hardware.
#![cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]

mod calibration;
mod heap;
mod pauses;
mod queue;
mod report;

#[cfg(target_arch = "xtensa")]
mod callbacks;
#[cfg(target_arch = "xtensa")]
mod controller;
#[cfg(target_arch = "xtensa")]
mod link;
#[cfg(target_arch = "xtensa")]
mod packet;
#[cfg(target_arch = "xtensa")]
mod phy;
#[cfg(target_arch = "xtensa")]
mod services;

pub use calibration::AT as CALIBRATION_AT;
pub use heap::HeapUse;

#[cfg(target_arch = "xtensa")]
pub use {
    callbacks::callbacks,
    controller::{MAX_PACKET, Radio, SendError, StartError, replaced_functions},
    packet::{Packet, dropped_reports},
    phy::Calibration,
    services::{heap_use, longest_pause},
};

/// For a test that takes the place of the closed library. It cannot also start the radio.
#[cfg(all(target_arch = "xtensa", feature = "callback-test"))]
pub mod callback_test {
    pub use crate::{callbacks::TABLE, services::give_memory};
}

/// Of the library's own thread. Priorities from 28 up are for the radio, and two above this one
/// stay free.
pub const PRIORITY: u8 = 29;
