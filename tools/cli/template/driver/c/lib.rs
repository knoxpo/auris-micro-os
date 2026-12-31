//! A part on an I2C bus. The driver itself is C, in `driver.c`, and this is the only way to it from Rust.
//!
//! **C code shares the memory of the firmware and can corrupt it.** Rust does not check what is in it.
#![no_std]

use core::ffi::c_void;

use embedded_hal::{delay::DelayNs, i2c::I2c};

// CHANGE: what your part measures, with the unit in the name, such as `millicelsius: i32`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub raw: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error<E> {
    /// The bus failed, or nothing answered at the address.
    Bus(E),
    /// Another part has this address.
    WrongDevice,
    /// The C code broke the rules between it and this adapter, and returned this status. That is a
    /// mistake in the driver, and the memory of the program may be damaged.
    Driver(i32),
}

#[derive(Debug)]
pub struct {type}<B> {
    bus: B,
    address: u8,
}

impl<B: I2c> {type}<B> {
    /// Does nothing on the bus yet, because the part may not have power.
    pub const fn new(bus: B, address: u8) -> Self {
        Self { bus, address }
    }

    /// Measures once, and waits for it.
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
        // SAFETY: `port` and `found` are whole and have the layout of driver.h, and `caller` lives
        // longer than the call. Nothing else uses the three until it returns.
        let status = unsafe {
            c::{c}_measure(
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
            (c::OK, None) => Ok(Reading { raw: found.raw }),
            (c::WRONG_DEVICE, None) => Err(Error::WrongDevice),
            (_, None) => Err(Error::Driver(status)),
        }
    }
}

/// The same as in driver.h.
mod c {
    use super::c_void;

    pub const OK: i32 = 0;
    pub const BUS: i32 = 1;
    pub const WRONG_DEVICE: i32 = 2;

    #[repr(C)]
    pub struct Port {
        pub handle: *mut c_void,
        pub write: Option<unsafe extern "C" fn(*mut c_void, u8, *const u8, u32) -> i32>,
        pub read: Option<unsafe extern "C" fn(*mut c_void, u8, *mut u8, u32) -> i32>,
        pub wait_ms: Option<unsafe extern "C" fn(*mut c_void, u32)>,
    }

    #[repr(C)]
    #[derive(Debug, Default)]
    pub struct Reading {
        pub raw: u32,
    }

    unsafe extern "C" {
        pub fn {c}_measure(
            port: *const Port,
            port_size: u32,
            address: u8,
            reading: *mut Reading,
            reading_size: u32,
        ) -> i32;
    }
}

/// The most that the C code sends or receives at once.
// CHANGE: the longest transfer of your part.
const LONGEST: u32 = 2;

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
