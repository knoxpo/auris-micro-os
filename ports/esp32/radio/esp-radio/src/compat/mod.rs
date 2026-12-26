#![allow(dead_code)]

pub mod common;
pub mod malloc;
pub mod misc;
pub mod mutex;
pub mod queue;
pub mod semaphore;

pub(crate) const OSI_FUNCS_TIME_BLOCKING: u32 = u32::MAX;

#[unsafe(no_mangle)]
unsafe extern "C" fn __esp_radio_putchar(_c: u8) {}
