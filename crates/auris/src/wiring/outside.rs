//! What the board module gives to a driver from a package of the project.

use embedded_hal::delay::DelayNs;

use super::Sleep;
use crate::{
    ThreadCx,
    device::{Clock, Time},
};

/// The clock of a driver in a thread. The thread sleeps while the driver waits.
pub struct ThreadClock<'a>(Sleep<'a>);

impl<'a> ThreadClock<'a> {
    pub const fn new(cx: &'a ThreadCx) -> Self {
        Self(Sleep(cx))
    }
}

impl DelayNs for ThreadClock<'_> {
    fn delay_ns(&mut self, ns: u32) {
        self.0.delay_ns(ns);
    }
}

impl Clock for ThreadClock<'_> {
    fn now(&self) -> Time {
        Time(self.0.0.now().as_micros())
    }
}

#[cfg(feature = "async")]
mod task {
    use auris_start_esp32::wiring::{I2cBus, I2cError};
    use embedded_hal::i2c::{ErrorType, I2c, Operation};
    use embedded_hal_async::delay::DelayNs;

    use crate::{
        ThreadCx,
        device::{Clock, Time},
        embassy_time::{Delay, Instant},
    };

    /// The bus of a driver in an async task. It is not async yet: all tasks of the thread wait during a
    /// transfer.
    #[derive(Debug)]
    pub struct TaskBus(I2cBus);

    impl TaskBus {
        #[doc(hidden)]
        pub const fn __new(bus: I2cBus) -> Self {
            Self(bus)
        }
    }

    impl ErrorType for TaskBus {
        type Error = I2cError;
    }

    impl embedded_hal_async::i2c::I2c for TaskBus {
        async fn transaction(
            &mut self,
            address: u8,
            operations: &mut [Operation<'_>],
        ) -> Result<(), I2cError> {
            // SAFETY: safe code of a program runs only in threads. Interrupts belong to the drivers of the
            // chip, and a waker that is called there polls nothing. The kernel stops with a panic if somebody
            // polls this with interrupts masked and it has to wait.
            let cx = unsafe { ThreadCx::new() };
            self.0.in_thread(&cx).transaction(address, operations)
        }
    }

    /// The clock of a driver in an async task. Other tasks go on while the driver waits.
    #[derive(Debug)]
    pub struct TaskClock(());

    impl TaskClock {
        #[doc(hidden)]
        pub const fn __new() -> Self {
            Self(())
        }
    }

    impl DelayNs for TaskClock {
        async fn delay_ns(&mut self, ns: u32) {
            Delay.delay_ns(ns).await;
        }
    }

    impl Clock for TaskClock {
        fn now(&self) -> Time {
            Time(Instant::now().as_micros())
        }
    }
}

#[cfg(feature = "async")]
pub use task::{TaskBus, TaskClock};
