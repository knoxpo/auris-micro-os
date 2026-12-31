//! The registers of one peripheral behind a trait, so that tests on the computer can bring pretended
//! ones.

pub(crate) trait Block {
    /// The register at this offset.
    fn read(&self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
    /// Clears and sets bits of a register that others change too. Nothing comes in between.
    fn change(&mut self, offset: usize, clear: u32, set: u32);
}

#[cfg(target_arch = "xtensa")]
mod real {
    use crate::{cpu, reg};

    /// The peripheral at this address.
    pub(crate) struct Real(usize);

    impl Real {
        /// # Safety
        /// `base` must be a peripheral whose clock is on, and the caller may only use the parts of
        /// it that are its own. Registers that it shares have to go through `change`.
        pub(crate) const unsafe fn new(base: usize) -> Self {
            Self(base)
        }
    }

    impl super::Block for Real {
        #[inline]
        fn read(&self, offset: usize) -> u32 {
            // SAFETY: promised in `new`.
            unsafe { reg::read(self.0 + offset) }
        }

        #[inline]
        fn write(&mut self, offset: usize, value: u32) {
            // SAFETY: promised in `new`.
            unsafe { reg::write(self.0 + offset, value) }
        }

        fn change(&mut self, offset: usize, clear: u32, set: u32) {
            cpu::masked(|| self.write(offset, self.read(offset) & !clear | set));
        }
    }
}
#[cfg(target_arch = "xtensa")]
pub(crate) use real::Real;
