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
/// What the ROM prints before the number of the reason.
const REASON: &[u8] = b"rst:0x";
/// The reason after the reset line was used, and after the power came.
const RESET_LINE: &[u8] = b"rst:0x1 ";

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
    /// new ones. So only what follows the reset counts. A chip that prints no banner is shown as
    /// it is.
    fn wait_for_start(&mut self) -> io::Result<()> {
        let start = Instant::now();
        let mut seen = Vec::new();
        let mut bytes = [0; 4096];
        while start.elapsed() < Duration::from_millis(250)
            || reason(&seen).is_none() && start.elapsed() < Duration::from_secs(1)
        {
            match self.port.read(&mut bytes)? {
                0 => sleep(Duration::from_millis(10)),
                count => seen.extend(&bytes[..count]),
            }
        }
        seen.drain(..from_reset(&seen));
        self.first = seen;
        Ok(())
    }
}

/// Where the output since the reset begins: at the last banner. If the program has restarted by itself
/// since then, it is the banner of the reset, because its first crash has to show.
fn from_reset(seen: &[u8]) -> usize {
    let last = find_last(seen, BANNER).unwrap_or(0);
    if reason(seen).is_none_or(|reason| reason.starts_with(RESET_LINE)) {
        return last;
    }
    find_last(seen, RESET_LINE)
        .and_then(|at| find_last(&seen[..at], BANNER))
        .unwrap_or(last)
}

/// The reason that follows the last banner, once all of it has arrived.
fn reason(seen: &[u8]) -> Option<&[u8]> {
    let start = &seen[find_last(seen, BANNER)?..];
    let reason = &start[start
        .windows(REASON.len())
        .position(|part| part == REASON)?..];
    reason.contains(&b' ').then_some(reason)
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
        assert_eq!(&seen[from_reset(seen)..], b"ets Jul 29 2019\nslot A");
        assert_eq!(find_last(b"hello, 2 s", BANNER), None);
        assert_eq!(find_last(b"et", BANNER), None);
        assert_eq!(from_reset(b"hello, 2 s"), 0);
        // An older start by the reset line does not count.
        let seen = b"ets 1\n\nrst:0x1 (POWERON_RESET)\nold\nets 2\n\nrst:0x1 (POWERON_RESET)\nnew";
        assert_eq!(
            &seen[from_reset(seen)..],
            &seen[find_last(seen, BANNER).unwrap()..]
        );
    }

    #[test]
    fn a_program_that_restarts_at_once_shows_its_first_crash() {
        let seen = b"old\nets 1\n\nrst:0x1 (POWERON_RESET)\npanic one\nets 1\n\nrst:0x3 (SW_RESET)\npanic two\nets 1\n\nrst:0x3 (SW_RESET)\n";
        assert_eq!(&seen[from_reset(seen)..], &seen[4..]);
        // The reset itself was not seen, so nothing better is known than the last start.
        let seen = b"panic one\nets 1\n\nrst:0x3 (SW_RESET)\n";
        assert_eq!(from_reset(seen), 10);
    }

    #[test]
    fn a_reason_counts_once_it_is_there() {
        assert_eq!(reason(b"ets 1\n\nrst:0x"), None);
        assert_eq!(reason(b"rst:0x1 (POWERON_RESET)\nets 1\n\nrst:0x1"), None);
        assert_eq!(reason(b"ets 1\n\nrst:0x1 (P"), Some(&b"rst:0x1 (P"[..]));
    }
}
