//! The Bluetooth LE radio of the ESP32: Espressif's closed library, with everything around it done
//! by Auris. This started as a copy of esp-radio and esp-phy; see `ORIGIN.md`.
//!
//! It is the only package that may bring code from Espressif, and `esp-wifi-sys-esp32` with the
//! closed libraries is all it brings.
//!
//! [`Radio::start`] starts the controller. [`Radio::send`] and [`Radio::receive`] pass whole packets
//! of the Bluetooth host interface (HCI) from a thread. The host comes on top of that.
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
//! A program needs `-Tauris-radio.x` in its build script, next to `-Tauris-kernel.x`.
#![no_std]
// On this computer, only the tests use the parts without hardware.
#![cfg_attr(not(target_arch = "xtensa"), allow(dead_code))]

mod calibration;
mod heap;
mod queue;
mod report;

#[cfg(target_arch = "xtensa")]
mod callbacks;
#[cfg(target_arch = "xtensa")]
mod controller;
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
    controller::{MAX_PACKET, Radio, SendError, StartError},
    packet::{Packet, dropped_reports},
    phy::Calibration,
    services::heap_use,
};

/// Of the library's own thread. Priorities from 28 up are for the radio, and two above this one
/// stay free.
pub const PRIORITY: u8 = 29;
