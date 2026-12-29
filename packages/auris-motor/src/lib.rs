//! A typed motor, with manual updates or a queued background handle.
//!
//! A switched output has no speed control:
//! ```compile_fail
//! use auris_motor::{Drive, Motor};
//! fn invalid<D: Drive>(motor: &mut Motor<D>) { motor.set_speed(50).unwrap(); }
//! ```
#![no_std]

pub use auris_actuator_core::{
    self as core, Capabilities, Command, Drive, Error, Result, Servo, Status,
};
#[cfg(feature = "feedback")]
use auris_feedback::Sample;
use core::Motion;

#[cfg(feature = "background")]
pub type MotorHandle<D> = core::Handle<D, false>;

pub struct Motor<D: Drive> {
    motion: Motion<D>,
    #[cfg(feature = "feedback")]
    encoder: Option<Sample>,
    #[cfg(feature = "feedback")]
    velocity: Option<i64>,
}

core::commands!(Motor);

impl<D: Drive> Motor<D> {
    pub fn new(driver: D) -> Self {
        Self {
            motion: Motion::new(driver),
            #[cfg(feature = "feedback")]
            encoder: None,
            #[cfg(feature = "feedback")]
            velocity: None,
        }
    }
    pub fn controller(&self) -> &D {
        self.motion.controller()
    }
    /// Controller-specific configuration is available only while stopped.
    pub fn controller_mut(&mut self) -> Result<&mut D> {
        self.motion.controller_mut()
    }
    pub fn status(&self) -> Status {
        let status = self.motion.status();
        #[cfg(feature = "feedback")]
        let status = Status {
            encoder: self.encoder.and_then(|s| s.encoder),
            ..status
        };
        status
    }
    pub fn next_edge_us(&self) -> Option<u64> {
        self.motion.next_edge_us()
    }
    fn dispatch(&mut self, cmd: Command) -> Result<()> {
        self.motion.execute(cmd)
    }
    pub fn fail(&mut self, cause: Error) -> Result<()> {
        self.motion.fail(cause)
    }
    #[cfg(feature = "feedback")]
    pub fn feedback(&mut self, sample: Sample) -> Result<()> {
        if sample.encoder.is_none() {
            return self.fail(Error::FeedbackLost);
        }
        if let Some(previous) = self.encoder {
            if sample.at_us < previous.at_us {
                return self.fail(Error::Timing);
            }
            if sample.at_us > previous.at_us {
                self.velocity = auris_feedback::encoder_velocity(previous, sample);
                if self.velocity.is_none() {
                    return self.fail(Error::Overflow);
                }
            }
        }
        self.encoder = Some(sample);
        Ok(())
    }
    #[cfg(feature = "feedback")]
    pub fn encoder_edges_per_second(&self) -> Option<i64> {
        self.velocity
    }
    pub fn update(&mut self, now_us: u64) -> Result<()> {
        #[cfg(feature = "feedback")]
        if self.motion.status().running
            && let Some(sample) = self.encoder
            && now_us
                .checked_sub(sample.at_us)
                .is_none_or(|age| age > 1_000_000)
        {
            return self.fail(Error::FeedbackLost);
        }
        self.motion.update(now_us)
    }
    #[cfg(feature = "background")]
    pub fn service(&mut self, channel: &core::Channel, now_us: u64) -> Result<()> {
        channel.service(|command| {
            let result = command.map_or(Ok(()), |cmd| self.dispatch(cmd));
            let tick = self.update(now_us);
            (self.status(), tick.and(result))
        })
    }
    #[cfg(feature = "runtime")]
    pub fn runtime(&mut self) -> &mut dyn core::Device {
        self
    }
}

impl<D: Servo> Motor<D> {
    pub fn set_angle(&mut self, degrees: u16) -> Result<()> {
        self.dispatch(Command::SetAngle(degrees))
    }
}

#[cfg(feature = "runtime")]
impl<D: Drive> core::Device for Motor<D> {
    fn capabilities(&self) -> Capabilities {
        D::CAPABILITIES
    }
    fn execute(&mut self, command: Command) -> Result<()> {
        self.dispatch(command)
    }
    fn status(&self) -> Result<Status> {
        Ok(self.status())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Switch(bool);
    impl Drive for Switch {
        fn start(&mut self) -> Result<()> {
            self.0 = true;
            Ok(())
        }
        fn stop(&mut self) -> Result<()> {
            self.0 = false;
            Ok(())
        }
    }

    #[test]
    fn timed_motor_stops_at_deadline() {
        let mut motor = Motor::new(Switch(false));
        motor.run_for_ms(5).unwrap();
        motor.update(10).unwrap();
        motor.update(5009).unwrap();
        assert!(motor.controller().0);
        motor.update(5010).unwrap();
        assert!(!motor.controller().0);
    }

    #[cfg(feature = "runtime")]
    #[test]
    fn runtime_unavailable_command_does_not_start() {
        let mut motor = Motor::new(Switch(false));
        let runtime = motor.runtime();
        assert!(!runtime.capabilities().supports_speed());
        assert_eq!(runtime.set_speed(70), Err(Error::Unsupported));
        assert!(!runtime.status().unwrap().running);
    }

    #[cfg(feature = "feedback")]
    #[test]
    fn encoder_reports_observed_position_and_stale_feedback_stops() {
        let mut motor = Motor::new(Switch(false));
        let sample = Sample {
            encoder: Some(42),
            ..Sample::default()
        };
        motor.feedback(sample).unwrap();
        motor.start().unwrap();
        motor
            .feedback(Sample {
                encoder: Some(48),
                at_us: 500_000,
                ..sample
            })
            .unwrap();
        assert_eq!(motor.encoder_edges_per_second(), Some(12));
        assert_eq!(motor.status().encoder, Some(48));
        assert_eq!(motor.update(1_500_001), Err(Error::FeedbackLost));
        assert!(!motor.controller().0);
    }

    #[cfg(feature = "background")]
    #[test]
    fn background_and_manual_use_the_same_timer() {
        static CHANNEL: core::Channel = core::Channel::new();
        let mut handle = MotorHandle::<Switch>::new(&CHANNEL);
        let mut worker = Motor::new(Switch(false));
        let mut manual = Motor::new(Switch(false));
        handle.run_for_ms(2).unwrap();
        manual.run_for_ms(2).unwrap();
        for now in [50, 100, 2049, 2050, 3000] {
            worker.service(&CHANNEL, now).unwrap();
            manual.update(now).unwrap();
            assert_eq!(manual.status(), handle.status().unwrap());
        }
    }
}
