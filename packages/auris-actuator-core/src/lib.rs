//! Shared contracts for Auris actuators. All durations use monotonic microseconds.
#![no_std]

#[cfg(feature = "background")]
mod background;
#[cfg(feature = "background")]
pub use background::{Channel, Handle};
mod motion;
pub use motion::Motion;

// The background mailbox stores a deferred error in one atomic byte. Keep
// decoding in sync with the enum without casting bytes into Rust enums.
macro_rules! actuator_errors {
    ($($variant:ident),+ $(,)?) => {
        /// Latched faults require explicit clearance before restart. Bad commands do not
        /// start a device and do not count as hardware faults.
        #[repr(u8)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Error { $($variant),+ }

        #[cfg(feature = "background")]
        impl Error {
            const ALL: &[Self] = &[$(Self::$variant),+];
        }
    };
}

actuator_errors! {
    Io,
    InvalidValue,
    Unsupported,
    Busy,
    Timeout,
    Fault,
    Protocol,
    Overflow,
    Stall,
    NotRunning,
    Overload,
    FeedbackLost,
    DryRun,
    Blockage,
    NoFlow,
    Calibration,
    Timing,
    QueueFull,
}

pub type Result<T> = core::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Capabilities(u8);

impl Capabilities {
    pub const fn supports_speed(self) -> bool {
        self.0 & 1 != 0
    }
    pub const fn supports_reverse(self) -> bool {
        self.0 & 2 != 0
    }
    pub const fn supports_brake(self) -> bool {
        self.0 & 4 != 0
    }
    pub const fn supports_steps(self) -> bool {
        self.0 & 8 != 0
    }
    pub const fn supports_angle(self) -> bool {
        self.0 & 16 != 0
    }
    #[doc(hidden)]
    pub const fn from_bits(bits: u8) -> Self {
        Self(bits)
    }
}

/// Low-level signals supported by optional controller traits.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Speed(u8),
    Reversible,
    Brake,
    Stepper(bool),
    Servo(u16),
}

/// All drivers start de-energized and provide an idempotent stop.
pub trait Drive {
    /// A stop discards the commanded speed. Reapply speed before the next run.
    const RESETS_SPEED_ON_STOP: bool = false;
    fn start(&mut self) -> Result<()>;
    fn stop(&mut self) -> Result<()>;
    fn check_fault(&mut self) -> Result<()> {
        Ok(())
    }
    const CAPABILITIES: Capabilities = Capabilities(0);
    #[doc(hidden)]
    fn signal(&mut self, _signal: Signal) -> Result<()> {
        Err(Error::Unsupported)
    }
}

pub trait Speed: Drive {
    fn set_speed(&mut self, percent: u8) -> Result<()>;
}
pub trait Reversible: Drive {
    fn reverse(&mut self) -> Result<()>;
}
pub trait Brake: Drive {
    fn brake(&mut self) -> Result<()>;
}
pub trait Stepper: Reversible {
    fn pulse(&mut self, high: bool) -> Result<()>;
}
pub trait Servo: Drive {
    fn set_angle(&mut self, degrees: u16) -> Result<()>;
}

/// Put this inside a controller's `impl Drive` to advertise its optional traits.
/// Each branch names the corresponding Rust trait, so the compiler checks
/// that the advertised implementation exists.
#[macro_export]
macro_rules! capabilities {
    (@bit Speed) => { 1u8 };
    (@bit Reversible) => { 2u8 };
    (@bit Brake) => { 4u8 };
    (@bit Stepper) => { 8u8 };
    (@bit Servo) => { 16u8 };
    (@try Speed, $s:ident, $c:ident) => {
        if let $crate::Signal::Speed(v) = $c { return $crate::Speed::set_speed($s, v); }
    };
    (@try Reversible, $s:ident, $c:ident) => {
        if let $crate::Signal::Reversible = $c { return $crate::Reversible::reverse($s); }
    };
    (@try Brake, $s:ident, $c:ident) => {
        if let $crate::Signal::Brake = $c { return $crate::Brake::brake($s); }
    };
    (@try Stepper, $s:ident, $c:ident) => {
        if let $crate::Signal::Stepper(v) = $c { return $crate::Stepper::pulse($s, v); }
    };
    (@try Servo, $s:ident, $c:ident) => {
        if let $crate::Signal::Servo(v) = $c { return $crate::Servo::set_angle($s, v); }
    };
    ($($feature:ident),+ $(,)?) => {
        const CAPABILITIES: $crate::Capabilities =
            $crate::Capabilities::from_bits(0 $(| $crate::capabilities!(@bit $feature))+);
        fn signal(&mut self, signal: $crate::Signal) -> $crate::Result<()> {
            $($crate::capabilities!(@try $feature, self, signal);)+
            Err($crate::Error::Unsupported)
        }
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Start,
    Stop,
    ClearFault,
    SetSpeed(u8),
    Reverse,
    Brake,
    MoveSteps(u32),
    SetStepRate(u32),
    SetAcceleration(u32),
    SetAngle(u16),
    RunForMs(u32),
    DispenseMl(u32),
    SetFlowMlMin(u32),
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Status {
    pub running: bool,
    /// The bridge is actively braking and is still monitored for faults.
    pub braking: bool,
    pub fault: Option<Error>,
    /// Last command rejected by the service. Separate from a latched fault.
    pub last_error: Option<Error>,
    pub speed_percent: Option<u8>,
    pub reversed: bool,
    /// Commanded step position. Only `encoder` reports observed motion.
    pub position_steps: i64,
    pub encoder: Option<i64>,
    pub target_flow_ml_min: Option<u32>,
    pub measured_flow_ml_min: Option<u32>,
    pub measured_volume_ul: Option<u64>,
    pub estimated_volume_ul: Option<u64>,
    pub pressure_pa: Option<u32>,
    pub low_level: Option<bool>,
}

/// A borrowed, optional interface for heterogeneous devices. This is dispatch
/// over devices the board already owns, with no registration or allocator.
#[cfg(feature = "runtime")]
pub trait Device {
    fn capabilities(&self) -> Capabilities;
    fn execute(&mut self, command: Command) -> Result<()>;
    fn status(&self) -> Result<Status>;
    fn start(&mut self) -> Result<()> {
        self.execute(Command::Start)
    }
    fn stop(&mut self) -> Result<()> {
        self.execute(Command::Stop)
    }
    fn set_speed(&mut self, percent: u8) -> Result<()> {
        self.execute(Command::SetSpeed(percent))
    }
    fn reverse(&mut self) -> Result<()> {
        self.execute(Command::Reverse)
    }
}

/// Either variable speed or variable step rate, suitable for a pump drive.
pub trait Variable: Drive {}

/// Typed entry points shared between the owning device and its queue handle.
/// This keeps each operation gated by an actual controller trait.
#[doc(hidden)]
#[macro_export]
macro_rules! commands {
    ($name:ident $(, const $pump:ident)?) => {
        impl<D:$crate::Drive $(, const $pump:bool)?> $name<D $(, $pump)?> {
            pub fn start(&mut self) -> $crate::Result<()> { self.dispatch($crate::Command::Start) }
            pub fn stop(&mut self) -> $crate::Result<()> { self.dispatch($crate::Command::Stop) }
            pub fn run_for_ms(&mut self, ms:u32) -> $crate::Result<()> { self.dispatch($crate::Command::RunForMs(ms)) }
            pub fn clear_fault(&mut self) -> $crate::Result<()> { self.dispatch($crate::Command::ClearFault) }
            pub fn capabilities(&self) -> $crate::Capabilities { D::CAPABILITIES }
        }
        impl<D:$crate::Speed $(, const $pump:bool)?> $name<D $(, $pump)?> {
            pub fn set_speed(&mut self, percent:u8) -> $crate::Result<()> { self.dispatch($crate::Command::SetSpeed(percent)) }
        }
        impl<D:$crate::Reversible $(, const $pump:bool)?> $name<D $(, $pump)?> {
            pub fn reverse(&mut self) -> $crate::Result<()> { self.dispatch($crate::Command::Reverse) }
        }
        impl<D:$crate::Brake $(, const $pump:bool)?> $name<D $(, $pump)?> {
            pub fn brake(&mut self) -> $crate::Result<()> { self.dispatch($crate::Command::Brake) }
        }
        impl<D:$crate::Stepper $(, const $pump:bool)?> $name<D $(, $pump)?> {
            pub fn set_step_rate(&mut self, steps_per_second:u32) -> $crate::Result<()> {
                self.dispatch($crate::Command::SetStepRate(steps_per_second))
            }
            pub fn set_acceleration(&mut self, steps_per_second_squared:u32) -> $crate::Result<()> {
                self.dispatch($crate::Command::SetAcceleration(steps_per_second_squared))
            }
            pub fn move_steps(&mut self, steps:u32) -> $crate::Result<()> { self.dispatch($crate::Command::MoveSteps(steps)) }
        }
    };
}

#[cfg(test)]
mod tests;
