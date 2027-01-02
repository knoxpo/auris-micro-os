//! The temperature and humidity sensors SHT30, SHT31 and SHT35 from Sensirion on an I2C bus. The
//! driver itself is C, in `sht3x.c`, and this is the only way to it from Rust.
//!
//! **C code shares the memory of the firmware and can corrupt it.** Rust does not check what is in
//! `sht3x.c`.
//!
//! With a clock, it provides `sensor.climate.v1`, `sensor.temperature.v1` and `sensor.humidity.v1`: see
//! [`Sht3x::with_clock`].
//!
//! # Who may call it
//! Any thread, also several at once with a sensor each. [`Sht3x::measure`] waits for the bus and the
//! sensor in the thread that calls it, so it does not belong into an interrupt handler. `&mut self`
//! keeps two threads from using one sensor at the same time.
//!
//! # What the C code gets
//! The bus and the delay of the caller, through three functions of this adapter that live only as long
//! as the call. It uses no heap, no C library and no variables that stay.
#![no_std]

use core::ffi::c_void;

use embedded_hal::{delay::DelayNs, i2c::I2c};

mod class;
pub use class::WithClock;

/// If the pin ADDR of the sensor is low.
pub const ADDRESS: u8 = 0x44;
/// If the pin ADDR of the sensor is high.
pub const OTHER_ADDRESS: u8 = 0x45;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    /// Thousandths of a degree Celsius.
    pub millicelsius: i32,
    /// Relative humidity in thousandths of a percent.
    pub millipercent: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error<E> {
    /// The bus failed, or nothing answered at the address.
    Bus(E),
    /// The answer was damaged on the way, so there is no number.
    Checksum,
    /// The sensor cannot have this address.
    WrongAddress(u8),
    /// The C code broke the rules between it and this adapter, and returned this status. That is a
    /// mistake in the driver, and the memory of the program may be damaged.
    Driver(i32),
}

pub struct Sht3x<B> {
    bus: B,
    address: u8,
}

impl<B: I2c> Sht3x<B> {
    /// Does nothing on the bus yet.
    pub const fn new(bus: B, address: u8) -> Self {
        Self { bus, address }
    }

    /// Measures once, and takes about 17 ms and whatever `bus` allows for the two transfers. A sensor
    /// that lost its power or was plugged in later works at the next call.
    pub fn measure(&mut self, delay: &mut impl DelayNs) -> Result<Reading, Error<B::Error>> {
        let mut caller = Caller {
            bus: &mut self.bus,
            delay,
            address: self.address,
            error: None,
            broken: false,
        };
        let port = caller.port();
        let mut found = c::Reading::default();
        // SAFETY: `port` and `found` are whole and have the layout of sht3x.h, and `caller` lives
        // longer than the call. Nothing else uses the three until it returns.
        let status = unsafe {
            c::sht3x_measure(
                &raw const port,
                size_of::<c::Port>() as u32,
                self.address,
                &raw mut found,
                size_of::<c::Reading>() as u32,
            )
        };
        match (status, caller.error) {
            _ if caller.broken => Err(Error::Driver(status)),
            // Even if the C code should say that all is well.
            (_, Some(error)) => Err(Error::Bus(error)),
            (c::OK, None) => Ok(Reading {
                millicelsius: found.temperature,
                millipercent: found.humidity,
            }),
            (c::CHECKSUM, None) => Err(Error::Checksum),
            (c::ADDRESS, None) => Err(Error::WrongAddress(self.address)),
            (_, None) => Err(Error::Driver(status)),
        }
    }
}

/// The same as in sht3x.h.
mod c {
    use super::c_void;

    pub const OK: i32 = 0;
    pub const BUS: i32 = 1;
    pub const CHECKSUM: i32 = 2;
    pub const ADDRESS: i32 = 3;

    #[repr(C)]
    pub struct Port {
        pub handle: *mut c_void,
        pub write: Option<unsafe extern "C" fn(*mut c_void, u8, *const u8, u32) -> i32>,
        pub read: Option<unsafe extern "C" fn(*mut c_void, u8, *mut u8, u32) -> i32>,
        pub wait_ms: Option<unsafe extern "C" fn(*mut c_void, u32)>,
    }

    #[repr(C)]
    #[derive(Debug, Default, PartialEq)]
    pub struct Reading {
        pub temperature: i32,
        pub humidity: u32,
    }

    unsafe extern "C" {
        pub fn sht3x_measure(
            port: *const Port,
            port_size: u32,
            address: u8,
            reading: *mut Reading,
            reading_size: u32,
        ) -> i32;
    }
}

/// The most that the C code sends or receives at once.
const LONGEST: u32 = 6;

/// What stands behind the handle during one call.
struct Caller<'a, B: I2c, D> {
    bus: &'a mut B,
    delay: &'a mut D,
    address: u8,
    /// The first error of the bus.
    error: Option<B::Error>,
    /// The C code asked for something that it never needs.
    broken: bool,
}

/// A panic in one of these ends the program, because nothing may unwind through C.
impl<B: I2c, D: DelayNs> Caller<'_, B, D> {
    fn port(&mut self) -> c::Port {
        c::Port {
            handle: (&raw mut *self).cast(),
            write: Some(Self::write),
            read: Some(Self::read),
            wait_ms: Some(Self::wait_ms),
        }
    }

    unsafe extern "C" fn write(
        handle: *mut c_void,
        address: u8,
        bytes: *const u8,
        length: u32,
    ) -> i32 {
        // SAFETY: the C code gives back the handle of `port`, during the call that got it.
        let Some(caller) = (unsafe { handle.cast::<Self>().as_mut() }) else {
            return c::BUS;
        };
        if !caller.allows(address, bytes, length) {
            return c::BUS;
        }
        // SAFETY: not null, and the C code has so many bytes there. `allows` has limited them.
        let bytes = unsafe { core::slice::from_raw_parts(bytes, length as usize) };
        let result = caller.bus.write(address, bytes);
        caller.keep(result)
    }

    unsafe extern "C" fn read(
        handle: *mut c_void,
        address: u8,
        bytes: *mut u8,
        length: u32,
    ) -> i32 {
        // SAFETY: as in `write`.
        let Some(caller) = (unsafe { handle.cast::<Self>().as_mut() }) else {
            return c::BUS;
        };
        if !caller.allows(address, bytes, length) {
            return c::BUS;
        }
        // SAFETY: as in `write`. The C code has filled them, and nobody else uses them meanwhile.
        let bytes = unsafe { core::slice::from_raw_parts_mut(bytes, length as usize) };
        let result = caller.bus.read(address, bytes);
        caller.keep(result)
    }

    unsafe extern "C" fn wait_ms(handle: *mut c_void, ms: u32) {
        // SAFETY: as in `write`.
        if let Some(caller) = unsafe { handle.cast::<Self>().as_mut() } {
            caller.delay.delay_ms(ms);
        }
    }

    fn allows(&mut self, address: u8, bytes: *const u8, length: u32) -> bool {
        let good = address == self.address && !bytes.is_null() && (1..=LONGEST).contains(&length);
        self.broken |= !good;
        good
    }

    fn keep(&mut self, result: Result<(), B::Error>) -> i32 {
        match result {
            Ok(()) => c::OK,
            Err(error) => {
                self.error.get_or_insert(error);
                c::BUS
            }
        }
    }
}

#[cfg(test)]
mod tests;
