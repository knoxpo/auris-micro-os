use crate::{Capabilities, Command, Drive, Error, Result, Signal, Status};

const DEFAULT_RATE: u32 = 100;
const MAX_RATE: u32 = 100_000;
const SETUP_US: u64 = 3;

/// A cooperative, counted edge scheduler. Both worker and manual mode use
/// this state machine. Nothing here spins, sleeps, allocates or reads a clock.
pub struct Motion<D: Drive> {
    drive: D,
    status: Status,
    last: Option<u64>,
    duration: Option<u64>,
    remaining: Option<u32>,
    high: bool,
    due: Option<u64>,
    rate: u32,
    cruise: u32,
    acceleration: u32,
    ramp_at: Option<u64>,
    ramp_remainder: u64,
}

impl<D: Drive> Motion<D> {
    pub fn new(drive: D) -> Self {
        Self {
            drive,
            status: Status::default(),
            last: None,
            duration: None,
            remaining: None,
            high: false,
            due: None,
            rate: DEFAULT_RATE,
            cruise: DEFAULT_RATE,
            acceleration: 0,
            ramp_at: None,
            ramp_remainder: 0,
        }
    }
    pub fn status(&self) -> Status {
        self.status
    }
    pub fn controller(&self) -> &D {
        &self.drive
    }
    pub fn controller_mut(&mut self) -> Result<&mut D> {
        if self.status.running || self.status.braking {
            return Err(Error::Busy);
        }
        Ok(&mut self.drive)
    }
    pub fn rate(&self) -> u32 {
        self.rate
    }

    fn disable(&mut self) -> Result<()> {
        self.status.running = false;
        self.status.braking = false;
        if D::RESETS_SPEED_ON_STOP && self.status.speed_percent.is_some() {
            self.status.speed_percent = Some(0);
        }
        self.duration = None;
        self.remaining = None;
        self.due = None;
        self.ramp_at = None;
        self.ramp_remainder = 0;
        let pulse = if self.high {
            self.drive.signal(Signal::Stepper(false))
        } else {
            Ok(())
        };
        self.high = false;
        let stopped = self.drive.stop();
        stopped.and(pulse)
    }
    /// Try to de-energize even if returning an error. A failure to disable takes
    /// precedence so the caller knows that the output state is uncertain.
    pub fn fail(&mut self, cause: Error) -> Result<()> {
        let error = self.disable().err().unwrap_or(cause);
        self.status.fault = Some(error);
        Err(error)
    }
    fn checked(&mut self, result: Result<()>) -> Result<()> {
        match result {
            Ok(()) => Ok(()),
            Err(e) => self.fail(e),
        }
    }
    pub fn stop(&mut self) -> Result<()> {
        let result = self.disable();
        if let Err(error) = result {
            self.status.fault = Some(error);
        }
        result
    }
    fn signal(&mut self, signal: Signal) -> Result<()> {
        let result = self.drive.signal(signal);
        self.checked(result)
    }
    fn start(&mut self, steps: Option<u32>, duration: Option<u64>) -> Result<()> {
        if self.status.running {
            return Err(Error::Busy);
        }
        let result = self.drive.check_fault().and_then(|()| self.drive.start());
        self.checked(result)?;
        self.remaining = steps;
        self.duration = duration;
        self.last = None;
        self.rate = if self.acceleration > 0 {
            self.acceleration.isqrt().max(1).min(self.cruise)
        } else {
            self.cruise
        };
        self.status.running = true;
        self.status.braking = false;
        Ok(())
    }
    pub fn execute(&mut self, command: Command) -> Result<()> {
        use Command::*;
        command.validate(D::CAPABILITIES, false)?;
        if let Some(e) = self.status.fault
            && !matches!(command, Stop | ClearFault)
        {
            return Err(e);
        }
        match command {
            Start => self.start(None, None),
            Stop => self.stop(),
            ClearFault => {
                if self.status.running {
                    return Err(Error::Busy);
                }
                self.stop()?;
                let result = self.drive.check_fault();
                self.checked(result)?;
                self.status.fault = None;
                Ok(())
            }
            Reverse => {
                if self.status.running && D::CAPABILITIES.supports_steps() {
                    return Err(Error::Busy);
                }
                self.signal(Signal::Reversible)?;
                self.status.reversed = !self.status.reversed;
                Ok(())
            }
            SetSpeed(speed) => {
                self.signal(Signal::Speed(speed))?;
                self.status.speed_percent = Some(speed);
                Ok(())
            }
            Brake => {
                self.signal(Signal::Brake)?;
                self.duration = None;
                self.status.running = false;
                self.status.braking = true;
                Ok(())
            }
            MoveSteps(steps) => self.start(Some(steps), None),
            SetStepRate(rate) => {
                self.cruise = rate;
                if self.acceleration == 0 {
                    self.rate = rate;
                }
                Ok(())
            }
            SetAcceleration(accel) => {
                self.acceleration = accel;
                self.ramp_remainder = 0;
                if accel == 0 {
                    self.rate = self.cruise;
                }
                Ok(())
            }
            SetAngle(degrees) => {
                self.signal(Signal::Servo(degrees))?;
                self.status.speed_percent = None;
                Ok(())
            }
            RunForMs(ms) => self.start(None, Some(u64::from(ms) * 1000)),
            _ => Err(Error::Unsupported),
        }
    }

    /// Return the earliest next edge, for a timer-driven executor.
    pub fn next_edge_us(&self) -> Option<u64> {
        self.due
    }

    pub fn update(&mut self, now_us: u64) -> Result<()> {
        if let Some(e) = self.status.fault {
            return Err(e);
        }
        if self.status.running || self.status.braking {
            let result = self.drive.check_fault();
            self.checked(result)?;
        }
        if !self.status.running {
            return Ok(());
        }
        let Some(elapsed) = now_us.checked_sub(self.last.replace(now_us).unwrap_or(now_us)) else {
            return self.fail(Error::Timing);
        };
        if let Some(left) = self.duration.as_mut() {
            if elapsed >= *left {
                return self.stop();
            }
            *left -= elapsed;
        }
        if D::CAPABILITIES.supports_steps() {
            let result = self.step(now_us);
            self.checked(result)?;
        }
        Ok(())
    }
    fn ramp(&mut self, now: u64) {
        let then = self.ramp_at.replace(now).unwrap_or(now);
        if self.acceleration == 0 {
            return;
        }
        // v² <= 2*a*s permits braking before the final edge. Compute with
        // saturating integers and carry fractions between updates.
        let limit = self
            .remaining
            .map_or(self.cruise, |steps| {
                let stop_rate = (2 * u64::from(self.acceleration))
                    .saturating_mul(u64::from(steps))
                    .isqrt();
                stop_rate.min(u64::from(self.cruise)) as u32
            })
            .max(1);
        let dv = u64::from(self.acceleration)
            .saturating_mul(now - then)
            .saturating_add(self.ramp_remainder);
        self.ramp_remainder = dv % 1_000_000;
        let change = (dv / 1_000_000).min(u64::from(MAX_RATE)) as u32;
        self.rate = if self.rate > limit {
            self.rate.saturating_sub(change).max(limit)
        } else {
            (self.rate + change).min(limit)
        };
    }
    fn step(&mut self, now: u64) -> Result<()> {
        let Some(due) = self.due else {
            self.ramp_at = Some(now);
            self.due = Some(now.checked_add(SETUP_US).ok_or(Error::Overflow)?);
            return Ok(());
        };
        if now < due {
            return Ok(());
        }
        // Never emit a burst of overdue edges. A prolonged stall faults.
        if now - due > (2_000_000 / u64::from(self.rate)).max(2_000) {
            return Err(Error::Timing);
        }
        if !self.high {
            self.ramp(now);
        }
        let high = !self.high;
        self.drive.signal(Signal::Stepper(high))?;
        self.high = high;
        if high {
            let delta = if self.status.reversed { -1 } else { 1 };
            self.status.position_steps = self
                .status
                .position_steps
                .checked_add(delta)
                .ok_or(Error::Overflow)?;
            if let Some(left) = &mut self.remaining {
                *left -= 1;
            }
        } else if self.remaining == Some(0) {
            return self.disable();
        }
        let half = 500_000_u64.div_ceil(u64::from(self.rate)).max(SETUP_US);
        self.due = Some(now.checked_add(half).ok_or(Error::Overflow)?);
        Ok(())
    }
}

impl<D: Drive> Drop for Motion<D> {
    fn drop(&mut self) {
        let _ = self.disable();
    }
}

impl Command {
    pub fn validate(self, cap: Capabilities, pump: bool) -> Result<()> {
        use Command::*;
        match self {
            SetSpeed(_) if !cap.supports_speed() => Err(Error::Unsupported),
            Reverse if !cap.supports_reverse() => Err(Error::Unsupported),
            Brake if !cap.supports_brake() => Err(Error::Unsupported),
            MoveSteps(_) | SetStepRate(_) | SetAcceleration(_) if !cap.supports_steps() => {
                Err(Error::Unsupported)
            }
            SetAngle(_) if !cap.supports_angle() || pump => Err(Error::Unsupported),
            DispenseMl(_) if !pump => Err(Error::Unsupported),
            SetFlowMlMin(_) if !pump || !(cap.supports_speed() || cap.supports_steps()) => {
                Err(Error::Unsupported)
            }
            SetSpeed(101..) | SetAngle(181..) | MoveSteps(0) | SetStepRate(0) | RunForMs(0)
            | SetFlowMlMin(0) | DispenseMl(0) => Err(Error::InvalidValue),
            SetStepRate(value) if value > MAX_RATE => Err(Error::InvalidValue),
            _ => Ok(()),
        }
    }
}
