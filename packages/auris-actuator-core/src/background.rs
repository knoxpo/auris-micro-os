//! Each device has one static channel. Only the worker owns the actual outputs.
//! A nonblocking lock avoids priority inversion and work in interrupt context.
use crate::{Command, Drive, Error, Result, Servo, Status, Variable};
use core::{
    cell::UnsafeCell,
    marker::PhantomData,
    sync::atomic::{AtomicBool, AtomicU8, Ordering},
};

const CAPACITY: usize = 8;
const NO_ERROR: u8 = u8::MAX;
const _: () = assert!(Error::ALL.len() <= NO_ERROR as usize);

struct State {
    commands: [Command; CAPACITY],
    start: usize,
    len: usize,
    status: Option<Status>,
}

pub struct Channel {
    locked: AtomicBool,
    halt: AtomicBool,
    deferred_error: AtomicU8,
    state: UnsafeCell<State>,
}

// SAFETY: State is Send. Only with() can access its contents, and it obtains
// an exclusive lock with acquire/release ordering before forming a reference.
unsafe impl Sync for Channel {}

impl Default for Channel {
    fn default() -> Self {
        Self::new()
    }
}

impl Channel {
    pub const fn new() -> Self {
        Self {
            locked: AtomicBool::new(false),
            halt: AtomicBool::new(false),
            deferred_error: AtomicU8::new(NO_ERROR),
            state: UnsafeCell::new(State {
                commands: [Command::Stop; CAPACITY],
                start: 0,
                len: 0,
                status: None,
            }),
        }
    }
    fn with<T>(&self, run: impl FnOnce(&mut State) -> T) -> Result<T> {
        self.locked
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .map_err(|_| Error::Busy)?;
        struct Unlock<'a>(&'a AtomicBool);
        impl Drop for Unlock<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        let _unlock = Unlock(&self.locked);
        // SAFETY: _unlock owns the exclusive lock for the duration of run.
        Ok(run(unsafe { &mut *self.state.get() }))
    }
    fn submit(&self, command: Command) -> Result<()> {
        if command == Command::Stop {
            self.halt.store(true, Ordering::Release);
            return Ok(());
        }
        self.with(|state| {
            if self.halt.load(Ordering::Acquire) {
                return Err(Error::Busy);
            }
            let fault = state.status.and_then(|s| s.fault);
            // A queued reset cannot acknowledge a failure the application
            // could not possibly have observed yet.
            if command == Command::ClearFault {
                if fault.is_none() {
                    return Err(Error::InvalidValue);
                }
            } else if let Some(error) = fault {
                return Err(error);
            }
            if state.len == CAPACITY {
                return Err(Error::QueueFull);
            }
            state.commands[(state.start + state.len) % CAPACITY] = command;
            state.len += 1;
            Ok(())
        })?
    }
    fn take(&self) -> Option<Command> {
        if self.halt.load(Ordering::Acquire) {
            // Even if a producer holds the lock, stop immediately and leave the
            // halt set until the outstanding commands have been discarded.
            let _ = self.with(|state| {
                state.len = 0;
                self.halt.store(false, Ordering::Release);
            });
            return Some(Command::Stop);
        }
        self.with(|state| {
            if state.len == 0 {
                return None;
            }
            let cmd = state.commands[state.start];
            state.start = (state.start + 1) % CAPACITY;
            state.len -= 1;
            Some(cmd)
        })
        .ok()
        .flatten()
    }
    /// Consume at most one command and tick the device. Never hold the lock
    /// over hardware I/O. Retain the most recent error until the mailbox can
    /// publish it, even when later ticks succeed.
    pub fn service(
        &self,
        tick: impl FnOnce(Option<Command>) -> (Status, Result<()>),
    ) -> Result<()> {
        let (mut status, result) = tick(self.take());
        let published = self.with(|state| {
            if status.fault.is_some() && state.status.is_none_or(|old| old.fault.is_none()) {
                state.len = 0;
            }
            let deferred = self.deferred_error.swap(NO_ERROR, Ordering::AcqRel);
            status.last_error = result
                .err()
                .or_else(|| Error::ALL.get(usize::from(deferred)).copied())
                .or_else(|| state.status.and_then(|s| s.last_error));
            state.status = Some(status);
        });
        if published.is_err()
            && let Err(error) = result
        {
            self.deferred_error.store(error as u8, Ordering::Release);
        }
        result
    }
    fn snapshot(&self) -> Result<Status> {
        self.with(|state| {
            let status = state.status.unwrap_or_default();
            if let Some(last) = state.status.as_mut() {
                last.last_error = None;
            }
            status
        })
    }
}

#[test]
fn contention_after_dequeue_retains_the_error_until_read() {
    let channel = Channel::new();
    channel.submit(Command::Start).unwrap();
    let result = channel.service(|cmd| {
        assert_eq!(cmd, Some(Command::Start));
        // A status reader acquires the lock while the worker is in the driver.
        assert!(!channel.locked.swap(true, Ordering::Acquire));
        (Status::default(), Err(Error::Calibration))
    });
    assert_eq!(result, Err(Error::Calibration));
    channel.service(|_| (Status::default(), Ok(()))).unwrap();
    channel.locked.store(false, Ordering::Release);
    channel
        .service(|cmd| {
            assert_eq!(cmd, None);
            (Status::default(), Ok(()))
        })
        .unwrap();
    assert_eq!(
        channel.snapshot().unwrap().last_error,
        Some(Error::Calibration)
    );
    assert_eq!(channel.snapshot().unwrap().last_error, None);
}

/// Accepted commands are queued. Read status to check the worker's result.
pub struct Handle<D: Drive, const PUMP: bool> {
    channel: &'static Channel,
    device: PhantomData<fn() -> D>,
}

impl<D: Drive, const PUMP: bool> Handle<D, PUMP> {
    pub const fn new(channel: &'static Channel) -> Self {
        Self {
            channel,
            device: PhantomData,
        }
    }
    fn dispatch(&mut self, command: Command) -> Result<()> {
        command.validate(D::CAPABILITIES, PUMP)?;
        self.channel.submit(command)
    }
    pub fn status(&self) -> Result<Status> {
        self.channel.snapshot()
    }
    #[cfg(feature = "runtime")]
    pub fn runtime(&mut self) -> &mut dyn crate::Device {
        self
    }
}

crate::commands!(Handle, const PUMP);

impl<D: Servo> Handle<D, false> {
    pub fn set_angle(&mut self, degrees: u16) -> Result<()> {
        self.dispatch(Command::SetAngle(degrees))
    }
}

impl<D: Drive> Handle<D, true> {
    pub fn dispense_ml(&mut self, ml: u32) -> Result<()> {
        self.dispatch(Command::DispenseMl(ml))
    }
    pub fn measured_volume_ml(&self) -> Result<u64> {
        self.status()?
            .measured_volume_ul
            .map(|v| v / 1000)
            .ok_or(Error::FeedbackLost)
    }
}

impl<D: Variable> Handle<D, true> {
    pub fn set_flow_ml_min(&mut self, rate: u32) -> Result<()> {
        self.dispatch(Command::SetFlowMlMin(rate))
    }
}

#[cfg(feature = "runtime")]
impl<D: Drive, const PUMP: bool> crate::Device for Handle<D, PUMP> {
    fn capabilities(&self) -> crate::Capabilities {
        D::CAPABILITIES
    }
    fn execute(&mut self, cmd: Command) -> Result<()> {
        self.dispatch(cmd)
    }
    fn status(&self) -> Result<Status> {
        self.channel.snapshot()
    }
}
