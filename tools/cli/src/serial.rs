//! The board's serial port at 115200 baud. Every system has its own way to set it up and to move
//! the two lines that reset the chip.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
use unix::Port;
#[cfg(unix)]
pub use unix::{has_no_lines, on_ctrl_c};
#[cfg(windows)]
use windows::Port;
#[cfg(windows)]
pub use windows::{has_no_lines, on_ctrl_c};

use std::{
    io,
    path::Path,
    thread::sleep,
    time::{Duration, Instant},
};

use crate::output::Failure;

/// The first thing that the ROM of the ESP32 prints at each start.
const BANNER: &[u8] = b"ets ";

pub struct Serial {
    port: Port,
    /// What arrived while `reset` waited for the new start.
    first: Vec<u8>,
}

impl Serial {
    pub fn open(port: &Path) -> Result<Self, Failure> {
        let port = Port::open(port)?;
        Ok(Self {
            port,
            first: Vec::new(),
        })
    }

    pub fn reset(&mut self) -> io::Result<()> {
        self.port.reset()?;
        self.wait_for_start()
    }

    /// Resets a board that has run since `reset` or `release`, so with both lines off.
    pub fn restart(&mut self) -> io::Result<()> {
        self.port.restart()?;
        self.wait_for_start()
    }

    /// Lets the board run on, without a reset.
    pub fn release(&self) -> io::Result<()> {
        self.port.release()
    }

    /// Returns 0 if there is no new data.
    pub fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        if self.first.is_empty() {
            return self.port.read(bytes);
        }
        let count = self.first.len().min(bytes.len());
        bytes[..count].copy_from_slice(&self.first[..count]);
        self.first.drain(..count);
        Ok(count)
    }

    /// Hands all of it to the system.
    pub fn write(&mut self, mut bytes: &[u8]) -> io::Result<()> {
        let mut last = Instant::now();
        while !bytes.is_empty() {
            match self.port.write(bytes)? {
                0 if last.elapsed() > Duration::from_secs(5) => {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                0 => sleep(Duration::from_millis(1)),
                count => {
                    bytes = &bytes[count..];
                    last = Instant::now();
                }
            }
        }
        Ok(())
    }

    /// macOS can deliver old bytes many times over, also after the reset, until the chip sends
    /// new ones. So only what follows the banner of the new start counts. A chip that prints no
    /// banner is shown as it is.
    fn wait_for_start(&mut self) -> io::Result<()> {
        let start = Instant::now();
        let mut seen = Vec::new();
        let mut bytes = [0; 4096];
        while start.elapsed() < Duration::from_millis(250)
            || find_last(&seen, BANNER).is_none() && start.elapsed() < Duration::from_secs(1)
        {
            match self.port.read(&mut bytes)? {
                0 => sleep(Duration::from_millis(10)),
                count => seen.extend(&bytes[..count]),
            }
        }
        seen.drain(..find_last(&seen, BANNER).unwrap_or(0));
        self.first = seen;
        Ok(())
    }
}

fn find_last(bytes: &[u8], text: &[u8]) -> Option<usize> {
    bytes.windows(text.len()).rposition(|part| part == text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_banner_is_the_new_start() {
        let seen = b"hello, 2 s\nhello, 2 s\nrst:ets Jul 29\nrst:ets Jul 29 2019\nslot A";
        let at = find_last(seen, BANNER).unwrap();
        assert_eq!(&seen[at..], b"ets Jul 29 2019\nslot A");
        assert_eq!(find_last(b"hello, 2 s", BANNER), None);
        assert_eq!(find_last(b"et", BANNER), None);
    }
}
