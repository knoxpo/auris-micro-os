//! Timestamped measurements. A counter reading is a cumulative total, never a
//! pulse frequency. Volume uses that total even when the sample period jitters.
#![no_std]

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Sample {
    pub at_us: u64,
    pub pulses: Option<u64>,
    pub pressure_pa: Option<u32>,
    pub low_level: Option<bool>,
    pub encoder: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeasurementError {
    InvalidCalibration,
    CounterReset,
    TimeReversed,
    Overflow,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flow {
    pub volume_ul: u64,
    pub ml_min: Option<u32>,
    pub last_progress_us: u64,
}

#[derive(Debug)]
pub struct Meter {
    pulses_per_litre: u32,
    baseline: u64,
    previous: u64,
    previous_at: u64,
    rate_start: u64,
    rate_at: u64,
    flow: Flow,
}

impl Meter {
    pub fn new(pulses_per_litre: u32, at_us: u64, counter: u64) -> Result<Self, MeasurementError> {
        if pulses_per_litre == 0 {
            return Err(MeasurementError::InvalidCalibration);
        }
        Ok(Self {
            pulses_per_litre,
            baseline: counter,
            previous: counter,
            previous_at: at_us,
            rate_start: counter,
            rate_at: at_us,
            flow: Flow {
                last_progress_us: at_us,
                ..Flow::default()
            },
        })
    }
    pub fn flow(&self) -> Flow {
        self.flow
    }

    /// Sample continuously, and compute a fresh flow rate over windows of at
    /// least 100 ms. The counter must be extended across hardware rollovers.
    pub fn read(&mut self, at_us: u64, counter: u64) -> Result<Flow, MeasurementError> {
        use MeasurementError::*;
        if at_us < self.previous_at {
            return Err(TimeReversed);
        }
        if counter < self.previous {
            return Err(CounterReset);
        }
        let volume = (counter - self.baseline)
            .checked_mul(1_000_000)
            .ok_or(Overflow)?
            / u64::from(self.pulses_per_litre);
        let elapsed = at_us - self.rate_at;
        if elapsed >= 100_000 {
            let scaled = (counter - self.rate_start)
                .checked_mul(60_000_000_000)
                .ok_or(Overflow)?;
            let divisor = elapsed
                .checked_mul(u64::from(self.pulses_per_litre))
                .ok_or(Overflow)?;
            let rate = (scaled / divisor).try_into().map_err(|_| Overflow)?;
            self.flow.ml_min = Some(rate);
            self.rate_at = at_us;
            self.rate_start = counter;
        }
        if counter != self.previous {
            self.flow.last_progress_us = at_us;
        }
        self.previous = counter;
        self.previous_at = at_us;
        self.flow.volume_ul = volume;
        Ok(self.flow)
    }
}

/// Signed encoder velocity from two counts. Units are encoder edges per second.
pub fn encoder_velocity(previous: Sample, current: Sample) -> Option<i64> {
    let dt = i64::try_from(current.at_us.checked_sub(previous.at_us)?).ok()?;
    let delta = current.encoder?.checked_sub(previous.encoder?)?;
    delta.checked_mul(1_000_000)?.checked_div(dt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_volume_over_irregular_windows() {
        let mut meter = Meter::new(1000, 0, 500).unwrap();
        assert_eq!(meter.read(55_000, 501).unwrap().ml_min, None);
        let flow = meter.read(200_000, 502).unwrap();
        assert_eq!(flow.ml_min, Some(600));
        assert_eq!(flow.volume_ul, 2000);
        let idle = meter.read(995_000, 502).unwrap();
        assert_eq!(idle.ml_min, Some(0));
        assert_eq!(idle.last_progress_us, 200_000);
        assert_eq!(meter.read(998_000, 1), Err(MeasurementError::CounterReset));
        assert_eq!(meter.read(0, 502), Err(MeasurementError::TimeReversed));
        assert_eq!(
            meter.read(1_000_000, u64::MAX),
            Err(MeasurementError::Overflow)
        );
    }

    #[test]
    fn encoder_reports_negative_and_invalid_intervals() {
        let a = Sample {
            encoder: Some(120),
            ..Sample::default()
        };
        let b = Sample {
            encoder: Some(70),
            at_us: 250_000,
            ..a
        };
        assert_eq!(encoder_velocity(a, b), Some(-200));
        assert_eq!(encoder_velocity(b, a), None);
        assert_eq!(encoder_velocity(a, a), None);
    }
}
