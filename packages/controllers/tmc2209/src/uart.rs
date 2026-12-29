//! Single-wire protocol from Analog Devices TMC2209 rev 1.09, sections 4 and 5.
//! The transport owns any electrical turn-around. It must have bounded reads,
//! writes and flush operations. Reads may be partial. An invalid response is
//! reported without retrying writes, which could already have taken effect.

use auris_actuator_core::{Error, Result};
use embedded_hal::delay::DelayNs;
use embedded_io::{ErrorKind, Read, Write};

const SYNC: u8 = 0x05;
const GCONF: u8 = 0x00;
const IFCNT: u8 = 0x02;
const IOIN: u8 = 0x06;
const IHOLD_IRUN: u8 = 0x10;
const TCOOLTHRS: u8 = 0x14;
const SGTHRS: u8 = 0x40;
const SG_RESULT: u8 = 0x41;
const CHOPCONF: u8 = 0x6c;
const DRV_STATUS: u8 = 0x6f;

fn crc(frame: &[u8]) -> u8 {
    let mut sum = 0u8;
    for &byte in frame {
        sum ^= byte.reverse_bits();
        for _ in 0..8 {
            sum = if sum & 0x80 == 0 {
                sum << 1
            } else {
                (sum << 1) ^ 7
            };
        }
    }
    sum
}

fn io(error: impl embedded_io::Error) -> Error {
    match error.kind() {
        ErrorKind::TimedOut => Error::Timeout,
        _ => Error::Io,
    }
}

/// Current register scales (0..31), in units of 1/32 of the hardware range
/// minus one. Even scale zero permits coil current. The current range depends
/// on the board. Delay uses the 0..15 IHOLDDELAY code.
#[derive(Debug, Clone, Copy)]
pub struct Current {
    pub hold: u8,
    pub run: u8,
    pub delay: u8,
}
impl Current {
    fn register(self) -> Result<u32> {
        if self.hold > self.run || self.run > 31 || self.delay > 15 {
            return Err(Error::InvalidValue);
        }
        Ok(u32::from(self.hold) | u32::from(self.run) << 8 | u32::from(self.delay) << 16)
    }
}

/// DRV_STATUS with a separately sampled StallGuard result. The readings are
/// not simultaneous. Assess stall only with a calibrated threshold and speed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Diagnostics {
    pub status: u32,
    pub load: u16,
}
impl Diagnostics {
    pub const fn standstill(self) -> bool {
        self.status & (1 << 31) != 0
    }
    pub const fn thermal_warning(self) -> bool {
        self.status & 1 != 0
    }
    pub const fn shutdown(self) -> bool {
        self.status & 2 != 0
    }
    pub const fn short_circuit(self) -> bool {
        self.status & 0x3c != 0
    }
    pub const fn open_load(self) -> bool {
        self.status & 0xc0 != 0
    }
    pub const fn current_scale(self) -> u8 {
        ((self.status >> 16) & 31) as u8
    }
    /// Caller verifies the configured velocity window for StallGuard4.
    pub const fn stall_below(self, threshold: u8) -> bool {
        !self.standstill() && self.status & (1 << 30) != 0 && self.load <= threshold as u16 * 2
    }
}

/// Register port for a single TMC2209. Configure only while STEP is idle and
/// the motor output disabled. Do not share its UART with unrelated traffic.
pub struct Uart<U, D> {
    port: U,
    address: u8,
    echo: bool,
    idle_us: u32,
    delay: D,
}

impl<U: Read + Write, D: DelayNs> Uart<U, D> {
    /// Set echo if RX also hears local TX. Pass the configured baud rate so
    /// the line can be idle for at least 12 bits before a new exchange.
    pub fn new(port: U, address: u8, baud: u32, echo: bool, delay: D) -> Result<Self> {
        if address > 3 || baud == 0 {
            return Err(Error::InvalidValue);
        }
        Ok(Self {
            port,
            address,
            echo,
            idle_us: 12_000_000u32.div_ceil(baud),
            delay,
        })
    }
    /// Recover the port, for example to reset it after a transport error.
    pub fn release(self) -> U {
        self.port
    }

    fn receive(&mut self, mut bytes: &mut [u8]) -> Result<()> {
        while !bytes.is_empty() {
            let n = self.port.read(bytes).map_err(io)?;
            if n == 0 {
                return Err(Error::Protocol);
            }
            bytes = &mut bytes[n..];
        }
        Ok(())
    }

    fn send(&mut self, mut frame: &[u8]) -> Result<()> {
        self.delay.delay_us(self.idle_us);
        let original = frame;
        while !frame.is_empty() {
            let n = self.port.write(frame).map_err(io)?;
            if n == 0 {
                return Err(Error::Io);
            }
            frame = &frame[n..];
        }
        self.port.flush().map_err(io)?;
        if self.echo {
            let mut bytes = [0u8; 8];
            let echo = &mut bytes[..original.len()];
            self.receive(echo)?;
            if echo != original {
                return Err(Error::Protocol);
            }
        }
        Ok(())
    }
    fn read(&mut self, register: u8) -> Result<u32> {
        let mut request = [SYNC, self.address, register, 0];
        request[3] = crc(&request[..3]);
        self.send(&request)?;
        let mut response = [0u8; 8];
        self.receive(&mut response)?;
        if response[..3] != [SYNC, 0xff, register] || crc(&response[..7]) != response[7] {
            return Err(Error::Protocol);
        }
        Ok(u32::from_be_bytes([
            response[3],
            response[4],
            response[5],
            response[6],
        ]))
    }
    fn write_checked(&mut self, register: u8, value: u32) -> Result<()> {
        let before = self.read(IFCNT)? as u8;
        let [a, b, c, d] = value.to_be_bytes();
        let mut frame = [SYNC, self.address, register | 0x80, a, b, c, d, 0];
        frame[7] = crc(&frame[..7]);
        self.send(&frame)?;
        if self.read(IFCNT)? as u8 != before.wrapping_add(1) {
            return Err(Error::Protocol);
        }
        Ok(())
    }

    /// Configure current and microsteps without replacing unrelated bits.
    /// Check controller identity and every write. Failure can leave partial
    /// changes, so keep the outputs disabled until reconfiguration succeeds.
    pub fn configure(&mut self, subdivision: u16, current: Current) -> Result<()> {
        if !subdivision.is_power_of_two() || subdivision > 256 {
            return Err(Error::InvalidValue);
        }
        let scales = current.register()?;
        if self.read(IOIN)? >> 24 != 0x21 {
            return Err(Error::Protocol);
        }
        let config = self.read(GCONF)?;
        let chop = self.read(CHOPCONF)?;
        let mres = 8 - subdivision.ilog2();
        self.write_checked(IHOLD_IRUN, scales)?;
        self.write_checked(CHOPCONF, (chop & !(15 << 24)) | (mres << 24))?;
        // pdn_disable and mstep_reg_select. Keep the board's current reference.
        self.write_checked(GCONF, config | (1 << 6) | (1 << 7))
    }
    /// Enable calibrated StallGuard4 DIAG reporting in StealthChop mode,
    /// or pass zero for tcoolthrs to disable. TCOOLTHRS is a 20-bit code.
    pub fn stall_guard(&mut self, threshold: u8, tcoolthrs: u32) -> Result<()> {
        if tcoolthrs > 0x000f_ffff {
            return Err(Error::InvalidValue);
        }
        self.write_checked(SGTHRS, u32::from(threshold))?;
        self.write_checked(TCOOLTHRS, tcoolthrs)
    }

    pub fn diagnostics(&mut self) -> Result<Diagnostics> {
        Ok(Diagnostics {
            status: self.read(DRV_STATUS)?,
            load: (self.read(SG_RESULT)? & 0x3ff) as u16,
        })
    }
}

#[cfg(test)]
mod tests;
