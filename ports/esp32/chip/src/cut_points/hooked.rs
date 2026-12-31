//! The modules `flash`, `serial` and `watchdog` of a test build. They pass everything on.

#[path = "../flash.rs"]
pub(super) mod plain_flash;
#[path = "../serial.rs"]
pub(super) mod plain_serial;
#[path = "../watchdog.rs"]
pub(super) mod plain_watchdog;

pub mod flash {
    use core::ops::{Deref, DerefMut};

    use auris_boot::Flash;

    pub use super::plain_flash::*;
    use super::{super::Operation, super::stop, plain_flash};

    /// Hides the one of the same name.
    pub struct RomFlash(plain_flash::RomFlash);

    impl RomFlash {
        /// # Safety
        /// As for the one that this stands in for.
        pub unsafe fn new() -> Self {
            // SAFETY: promised by the caller.
            Self(unsafe { plain_flash::RomFlash::new() })
        }
    }

    impl Deref for RomFlash {
        type Target = plain_flash::RomFlash;
        fn deref(&self) -> &Self::Target {
            &self.0
        }
    }

    impl DerefMut for RomFlash {
        fn deref_mut(&mut self) -> &mut Self::Target {
            &mut self.0
        }
    }

    impl Flash for RomFlash {
        type Error = FlashError;

        fn loadable(&mut self, offset: u32, length: u32) -> Result<bool, FlashError> {
            self.0.loadable(offset, length)
        }

        fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), FlashError> {
            stop::before(&mut self.0, Operation::Read(offset), &[]);
            self.0.read(offset, buf)
        }

        fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), FlashError> {
            stop::before(&mut self.0, Operation::Program(offset, data.len()), data);
            self.0.program(offset, data)?;
            stop::after();
            Ok(())
        }

        fn erase_sector(&mut self, offset: u32) -> Result<(), FlashError> {
            stop::before(&mut self.0, Operation::Erase(offset), &[]);
            self.0.erase_sector(offset)?;
            stop::after();
            Ok(())
        }
    }
}

pub mod serial {
    pub use super::plain_serial::*;
    use super::{super::stop, plain_serial};

    pub fn poll() -> Option<u8> {
        plain_serial::poll().inspect(|byte| stop::heard(*byte))
    }

    pub fn read() -> Option<u8> {
        plain_serial::read().inspect(|byte| stop::heard(*byte))
    }
}

pub mod watchdog {
    pub use super::plain_watchdog::*;
    use super::{super::stop, plain_watchdog};

    pub fn reset() -> ! {
        stop::restart();
        plain_watchdog::reset()
    }
}
