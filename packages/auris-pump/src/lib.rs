//! Metered or open-loop pump operation. Estimated volume is a separate
//! measurement from volume derived from a calibrated external flow counter.
#![no_std]

pub use auris_actuator_core::{
    self as core, Capabilities, Command, Drive, Error, Result, Status, Variable,
};
#[cfg(feature = "feedback")]
use auris_feedback::{Meter, Sample};
use core::Motion;

#[cfg(feature = "background")]
pub type PumpHandle<D> = core::Handle<D, true>;

/// Per-device calibration. A zero calibration constant means unavailable.
/// All limits must be set for the actual installation before operating a load.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Calibration {
    pub steps_per_ml: u32,
    pub full_flow_ml_min: u32,
    pub pulses_per_litre: u32,
    pub max_pressure_pa: u32,
    pub require_level: bool,
    pub no_flow_ms: u32,
    pub stale_ms: u32,
}

impl Default for Calibration {
    fn default() -> Self {
        Self {
            steps_per_ml: 0,
            full_flow_ml_min: 0,
            pulses_per_litre: 0,
            max_pressure_pa: 0,
            require_level: false,
            no_flow_ms: 5000,
            stale_ms: 1000,
        }
    }
}

pub struct Pump<D: Drive> {
    motion: Motion<D>,
    cal: Calibration,
    target: Option<u32>,
    dose_ul: Option<u64>,
    estimate: Option<u64>,
    fraction: u64,
    start_steps: i64,
    // Keep the speed for the elapsed interval even if the next tick stops the drive.
    last: Option<(u64, u8)>,
    #[cfg(feature = "feedback")]
    sample: Option<Sample>,
    #[cfg(feature = "feedback")]
    meter: Option<Meter>,
    #[cfg(feature = "feedback")]
    correction_at: u64,
}

core::commands!(Pump);

impl<D: Drive> Pump<D> {
    pub fn new(drive: D) -> Self {
        Self::with_calibration(drive, Calibration::default())
    }
    pub fn with_calibration(drive: D, cal: Calibration) -> Self {
        Self {
            motion: Motion::new(drive),
            cal,
            target: None,
            dose_ul: None,
            estimate: None,
            fraction: 0,
            start_steps: 0,
            last: None,
            #[cfg(feature = "feedback")]
            sample: None,
            #[cfg(feature = "feedback")]
            meter: None,
            #[cfg(feature = "feedback")]
            correction_at: 0,
        }
    }
    pub fn controller(&self) -> &D {
        self.motion.controller()
    }
    pub fn controller_mut(&mut self) -> Result<&mut D> {
        self.motion.controller_mut()
    }
    pub fn next_edge_us(&self) -> Option<u64> {
        self.motion.next_edge_us()
    }
    pub fn fail(&mut self, cause: Error) -> Result<()> {
        self.dose_ul = None;
        self.motion.fail(cause)
    }
    fn target_flow(&self) -> Option<u32> {
        // An ESC must not resume its previous flow via feedback after a stop.
        if D::RESETS_SPEED_ON_STOP && self.motion.status().speed_percent == Some(0) {
            None
        } else {
            self.target
        }
    }
    pub fn status(&self) -> Status {
        let status = Status {
            estimated_volume_ul: self.estimate,
            target_flow_ml_min: self.target_flow(),
            ..self.motion.status()
        };
        #[cfg(feature = "feedback")]
        let status = Status {
            measured_volume_ul: self.meter.as_ref().map(|m| m.flow().volume_ul),
            measured_flow_ml_min: self.meter.as_ref().and_then(|m| m.flow().ml_min),
            pressure_pa: self.sample.and_then(|s| s.pressure_pa),
            low_level: self.sample.and_then(|s| s.low_level),
            ..status
        };
        status
    }
    /// Whole millilitres from a meter. For fractions read status.measured_volume_ul.
    pub fn measured_volume_ml(&self) -> Result<u64> {
        self.status()
            .measured_volume_ul
            .map(|v| v / 1000)
            .ok_or(Error::FeedbackLost)
    }
    pub fn dispense_ml(&mut self, ml: u32) -> Result<()> {
        self.dispatch(Command::DispenseMl(ml))
    }

    #[cfg(feature = "feedback")]
    fn sample_check(&self) -> Result<()> {
        let s = self.sample.unwrap_or_default();
        if self.cal.require_level && s.low_level.is_none()
            || self.cal.pulses_per_litre > 0 && s.pulses.is_none()
            || self.cal.max_pressure_pa > 0 && s.pressure_pa.is_none()
        {
            return Err(Error::FeedbackLost);
        }
        if s.low_level == Some(true) {
            return Err(Error::DryRun);
        }
        if self.cal.max_pressure_pa > 0
            && s.pressure_pa.is_some_and(|p| p >= self.cal.max_pressure_pa)
        {
            if self.motion.status().running
                && self.meter.as_ref().is_some_and(|m| {
                    let flow = m.flow();
                    flow.ml_min == Some(0)
                        && s.at_us.saturating_sub(flow.last_progress_us) >= 100_000
                })
            {
                return Err(Error::Blockage);
            }
            return Err(Error::Overload);
        }
        Ok(())
    }

    /// Pass a timestamped, complete sample before starting a metered operation,
    /// then before every update. Report an input failure with fail(FeedbackLost).
    #[cfg(feature = "feedback")]
    pub fn feedback(&mut self, sample: Sample) -> Result<()> {
        if self.sample.is_some_and(|old| old.at_us > sample.at_us) {
            return self.fail(Error::Timing);
        }
        self.sample = Some(sample);
        if self.motion.status().running
            && let Some(meter) = &mut self.meter
        {
            let Some(count) = sample.pulses else {
                return self.fail(Error::FeedbackLost);
            };
            if meter.read(sample.at_us, count).is_err() {
                return self.fail(Error::FeedbackLost);
            }
        }
        if let Err(e) = self.sample_check() {
            return self.fail(e);
        }
        Ok(())
    }

    fn begin(&mut self, command: Command, dose_ul: Option<u64>) -> Result<()> {
        if self.motion.status().running {
            return Err(Error::Busy);
        }
        #[cfg(not(feature = "feedback"))]
        if self.cal.pulses_per_litre != 0 || self.cal.max_pressure_pa != 0 || self.cal.require_level
        {
            return Err(Error::Unsupported);
        }
        #[cfg(feature = "feedback")]
        {
            if let Err(e) = self.sample_check() {
                return self.fail(e);
            }
            if self.cal.pulses_per_litre > 0 {
                let sample = self.sample.ok_or(Error::FeedbackLost)?;
                self.meter = Some(
                    Meter::new(
                        self.cal.pulses_per_litre,
                        sample.at_us,
                        sample.pulses.ok_or(Error::FeedbackLost)?,
                    )
                    .map_err(|_| Error::Calibration)?,
                );
                self.correction_at = sample.at_us;
            }
        }
        self.motion.execute(command)?;
        self.last = None;
        self.dose_ul = dose_ul;
        self.start_steps = self.motion.status().position_steps;
        self.estimate = None;
        self.fraction = 0;
        Ok(())
    }

    fn dispense(&mut self, ml: u32) -> Result<()> {
        if self.motion.status().running {
            return Err(Error::Busy);
        }
        if D::CAPABILITIES.supports_speed() && self.motion.status().speed_percent.unwrap_or(0) == 0
        {
            return Err(Error::InvalidValue);
        }
        let dose = Some(u64::from(ml) * 1000);
        if self.cal.pulses_per_litre > 0 {
            return self.begin(Command::Start, dose);
        }
        if D::CAPABILITIES.supports_steps() {
            if self.cal.steps_per_ml == 0 {
                return Err(Error::Calibration);
            }
            let steps = ml
                .checked_mul(self.cal.steps_per_ml)
                .ok_or(Error::Overflow)?;
            return self.begin(Command::MoveSteps(steps), None);
        }
        if self.cal.full_flow_ml_min == 0 {
            return Err(Error::Calibration);
        }
        self.begin(Command::Start, dose)
    }

    fn flow(&mut self, rate: u32) -> Result<()> {
        if D::CAPABILITIES.supports_steps() {
            if self.cal.steps_per_ml == 0 {
                return Err(Error::Calibration);
            }
            let steps = (u64::from(rate) * u64::from(self.cal.steps_per_ml)).div_ceil(60);
            let steps = steps.try_into().map_err(|_| Error::Overflow)?;
            self.motion.execute(Command::SetStepRate(steps))?;
        } else {
            if self.cal.full_flow_ml_min == 0 {
                return Err(Error::Calibration);
            }
            if rate > self.cal.full_flow_ml_min {
                return Err(Error::InvalidValue);
            }
            let percent = (u64::from(rate) * 100).div_ceil(u64::from(self.cal.full_flow_ml_min));
            self.motion.execute(Command::SetSpeed(percent as u8))?;
        }
        self.target = Some(rate);
        Ok(())
    }

    fn dispatch(&mut self, command: Command) -> Result<()> {
        use Command::*;
        command.validate(D::CAPABILITIES, true)?;
        if let Some(fault) = self.motion.status().fault
            && !matches!(command, Stop | ClearFault)
        {
            return Err(fault);
        }
        match command {
            SetFlowMlMin(rate) => self.flow(rate),
            DispenseMl(ml) => self.dispense(ml),
            Start | RunForMs(_) | MoveSteps(_) => self.begin(command, None),
            SetSpeed(_) | SetStepRate(_) => {
                self.motion.execute(command)?;
                self.target = None;
                Ok(())
            }
            ClearFault => {
                #[cfg(feature = "feedback")]
                self.sample_check()?;
                self.motion.execute(command)
            }
            Stop | Brake => {
                self.dose_ul = None;
                self.motion.execute(command)
            }
            _ => self.motion.execute(command),
        }
    }

    fn update_estimate(&mut self, now_us: u64) -> Result<()> {
        if D::CAPABILITIES.supports_steps() {
            if self.cal.steps_per_ml > 0 {
                let steps = self
                    .motion
                    .status()
                    .position_steps
                    .abs_diff(self.start_steps);
                self.estimate = Some(
                    steps.checked_mul(1000).ok_or(Error::Overflow)?
                        / u64::from(self.cal.steps_per_ml),
                );
            }
        } else if self.cal.full_flow_ml_min > 0 {
            let next_speed = if D::CAPABILITIES.supports_speed() {
                self.motion.status().speed_percent.unwrap_or(0)
            } else {
                100
            };
            let (previous, speed) = self
                .last
                .replace((now_us, next_speed))
                .unwrap_or((now_us, next_speed));
            let dt = now_us.checked_sub(previous).ok_or(Error::Timing)?;
            let scaled = u64::from(self.cal.full_flow_ml_min) * u64::from(speed);
            let n = scaled
                .checked_mul(dt)
                .and_then(|a| a.checked_add(self.fraction))
                .ok_or(Error::Overflow)?;
            self.fraction = n % 6_000_000;
            self.estimate = Some(
                self.estimate
                    .unwrap_or(0)
                    .checked_add(n / 6_000_000)
                    .ok_or(Error::Overflow)?,
            );
        }
        Ok(())
    }

    #[cfg(feature = "feedback")]
    fn regulate(&mut self, now: u64) -> Result<()> {
        if let Some(sample) = self.sample
            && now
                .checked_sub(sample.at_us)
                .is_none_or(|age| age > u64::from(self.cal.stale_ms) * 1000)
        {
            return Err(Error::FeedbackLost);
        }
        let Some(meter) = &self.meter else {
            return Ok(());
        };
        let reading = meter.flow();
        if now.saturating_sub(reading.last_progress_us) >= u64::from(self.cal.no_flow_ms) * 1000 {
            return Err(Error::NoFlow);
        }
        let (Some(target), Some(actual)) = (self.target_flow(), reading.ml_min) else {
            return Ok(());
        };
        if now.saturating_sub(self.correction_at) < 100_000 || actual == target {
            return Ok(());
        }
        self.correction_at = now;
        // Apply at most 5% of the command range per observation. This bounds
        // corrections even when the pulse stream is sparse.
        let delta = i64::from(target) - i64::from(actual);
        if D::CAPABILITIES.supports_steps() {
            let current = i64::from(self.motion.rate());
            let max = (current / 20).max(1);
            let change =
                (delta.saturating_mul(i64::from(self.cal.steps_per_ml)) / 120).clamp(-max, max);
            self.motion.execute(Command::SetStepRate(
                (current + change).clamp(1, 100_000) as u32
            ))?;
        } else {
            let current = i64::from(self.motion.status().speed_percent.unwrap_or(0));
            let change = (delta * 50 / i64::from(self.cal.full_flow_ml_min)).clamp(-5, 5);
            self.motion
                .execute(Command::SetSpeed((current + change).clamp(1, 100) as u8))?;
        }
        Ok(())
    }

    pub fn update(&mut self, now_us: u64) -> Result<()> {
        let active = self.motion.status().running;
        #[cfg(feature = "feedback")]
        if active {
            // Stop before advancing another step once the meter reaches the dose.
            if let (Some(target), Some(meter)) = (self.dose_ul, self.meter.as_ref())
                && meter.flow().volume_ul >= target
            {
                return self.stop();
            }
            if let Err(e) = self.regulate(now_us) {
                return self.fail(e);
            }
        }
        self.motion.update(now_us)?;
        if !active {
            return Ok(());
        }
        if let Err(e) = self.update_estimate(now_us) {
            return self.fail(e);
        }
        if !self.motion.status().running {
            return Ok(());
        }
        if self.cal.pulses_per_litre == 0
            && let (Some(target), Some(estimated)) = (self.dose_ul, self.estimate)
            && estimated >= target
        {
            return self.stop();
        }
        Ok(())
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

impl<D: Variable> Pump<D> {
    pub fn set_flow_ml_min(&mut self, rate: u32) -> Result<()> {
        self.dispatch(Command::SetFlowMlMin(rate))
    }
}

#[cfg(feature = "runtime")]
impl<D: Drive> core::Device for Pump<D> {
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
mod tests;
