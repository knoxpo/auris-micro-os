use super::*;
use auris_actuator_core::{Reversible, Speed, Stepper, capabilities};

#[derive(Default)]
struct Pwm<const RESET: bool = false> {
    running: bool,
    speed: u8,
}
impl<const RESET: bool> Drive for Pwm<RESET> {
    capabilities!(Speed);
    const RESETS_SPEED_ON_STOP: bool = RESET;
    fn start(&mut self) -> Result<()> {
        self.running = true;
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        self.running = false;
        if RESET {
            self.speed = 0;
        }
        Ok(())
    }
}
impl<const RESET: bool> Speed for Pwm<RESET> {
    fn set_speed(&mut self, p: u8) -> Result<()> {
        self.speed = p;
        Ok(())
    }
}
impl<const RESET: bool> Variable for Pwm<RESET> {}

#[test]
fn esc_stop_clears_target_and_requires_a_fresh_command_to_dispense() {
    let mut pump = Pump::with_calibration(
        Pwm::<true>::default(),
        Calibration {
            full_flow_ml_min: 120,
            ..Default::default()
        },
    );
    pump.set_flow_ml_min(60).unwrap();
    pump.run_for_ms(1000).unwrap();
    pump.update(0).unwrap();
    pump.update(1_000_000).unwrap();
    assert_eq!(pump.status().estimated_volume_ul, Some(1000));
    assert_eq!(pump.status().speed_percent, Some(0));
    assert_eq!(pump.status().target_flow_ml_min, None);
    assert_eq!(pump.dispense_ml(1), Err(Error::InvalidValue));
    assert!(!pump.controller().running);
    pump.set_flow_ml_min(60).unwrap();
    pump.dispense_ml(1).unwrap();
    assert_eq!(pump.controller().speed, 50);
    pump.stop().unwrap();
    assert_eq!(pump.dispense_ml(1), Err(Error::InvalidValue));
    pump.set_speed(10).unwrap();
    pump.start().unwrap();
    assert_eq!(pump.fail(Error::Fault), Err(Error::Fault));
    pump.clear_fault().unwrap();
    assert_eq!(pump.dispense_ml(1), Err(Error::InvalidValue));
}

#[derive(Default)]
struct Axis(u32);
impl Drive for Axis {
    capabilities!(Stepper, Reversible);
    fn start(&mut self) -> Result<()> {
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        Ok(())
    }
}
impl Stepper for Axis {
    fn pulse(&mut self, high: bool) -> Result<()> {
        if high {
            self.0 += 1;
        }
        Ok(())
    }
}
impl Reversible for Axis {
    fn reverse(&mut self) -> Result<()> {
        Ok(())
    }
}
impl Variable for Axis {}

fn pwm() -> Pump<Pwm> {
    Pump::with_calibration(
        Pwm::default(),
        Calibration {
            full_flow_ml_min: 120,
            ..Default::default()
        },
    )
}

#[test]
fn dose_uses_counted_steps_or_rejects_missing_calibration() {
    let mut raw = Pump::new(Axis(0));
    assert_eq!(raw.dispense_ml(3), Err(Error::Calibration));
    assert_eq!(raw.set_flow_ml_min(30), Err(Error::Calibration));
    let mut pump = Pump::with_calibration(
        Axis(0),
        Calibration {
            steps_per_ml: 4,
            ..Default::default()
        },
    );
    assert_eq!(pump.dispense_ml(u32::MAX), Err(Error::Overflow));
    pump.set_flow_ml_min(1500).unwrap();
    pump.dispense_ml(3).unwrap();
    pump.update(0).unwrap();
    while let Some(due) = pump.next_edge_us() {
        pump.update(due).unwrap();
    }
    assert_eq!(pump.controller().0, 12);
    assert_eq!(pump.status().estimated_volume_ul, Some(3000));
    assert_eq!(pump.measured_volume_ml(), Err(Error::FeedbackLost));
}

#[test]
fn estimate_accumulates_fractional_units_without_drift() {
    let mut pump = pwm();
    assert_eq!(pump.dispense_ml(1), Err(Error::InvalidValue));
    assert_eq!(pump.set_speed(101), Err(Error::InvalidValue));
    assert_eq!(pump.set_flow_ml_min(121), Err(Error::InvalidValue));
    pump.set_flow_ml_min(60).unwrap();
    assert_eq!(pump.controller().speed, 50);
    pump.dispense_ml(1).unwrap();
    for t in (0..1_000_000).step_by(733) {
        pump.update(t).unwrap();
    }
    assert!(pump.status().running);
    pump.update(1_000_000).unwrap();
    assert!(!pump.controller().running);
    assert_eq!(pump.status().estimated_volume_ul, Some(1000));
    assert_eq!(pump.status().measured_volume_ul, None);
}

#[cfg(feature = "feedback")]
fn metered() -> Pump<Pwm> {
    Pump::with_calibration(
        Pwm::default(),
        Calibration {
            pulses_per_litre: 10_000,
            full_flow_ml_min: 120,
            max_pressure_pa: 1000,
            require_level: true,
            no_flow_ms: 500,
            stale_ms: 200,
            ..Default::default()
        },
    )
}
#[cfg(feature = "feedback")]
fn sample(at_us: u64, count: u64) -> Sample {
    Sample {
        at_us,
        pulses: Some(count),
        pressure_pa: Some(700),
        low_level: Some(false),
        ..Default::default()
    }
}

#[cfg(feature = "feedback")]
#[test]
fn feedback_regulates_speed_and_stops_at_measured_target() {
    let mut pump = metered();
    pump.feedback(sample(0, 342)).unwrap();
    pump.set_flow_ml_min(60).unwrap();
    pump.dispense_ml(1).unwrap();
    pump.update(0).unwrap();
    pump.feedback(sample(100_000, 342)).unwrap();
    pump.update(100_000).unwrap();
    assert_eq!(pump.controller().speed, 55);
    pump.feedback(sample(200_000, 344)).unwrap();
    pump.update(200_000).unwrap();
    assert_eq!(pump.controller().speed, 50);
    pump.feedback(sample(240_000, 352)).unwrap();
    pump.update(240_000).unwrap();
    assert_eq!(pump.measured_volume_ml(), Ok(1));
    assert_ne!(pump.status().estimated_volume_ul, Some(1000));
    assert!(!pump.controller().running);
}

#[cfg(feature = "feedback")]
#[test]
fn missing_and_stale_feedback_latch_until_a_valid_reset() {
    let mut pump = metered();
    assert_eq!(pump.start(), Err(Error::FeedbackLost));
    assert_eq!(pump.clear_fault(), Err(Error::FeedbackLost));
    pump.feedback(sample(50, 1)).unwrap();
    assert_eq!(pump.start(), Err(Error::FeedbackLost));
    pump.clear_fault().unwrap();
    assert!(!pump.controller().running);
    pump.start().unwrap();
    pump.update(50).unwrap();
    assert_eq!(pump.update(200_051), Err(Error::FeedbackLost));
    assert!(!pump.controller().running);
}

#[cfg(feature = "feedback")]
#[test]
fn distinguish_dry_run_blockage_and_no_flow() {
    let mut pump = metered();
    pump.feedback(sample(0, 0)).unwrap();
    pump.start().unwrap();
    assert_eq!(
        pump.feedback(Sample {
            low_level: Some(true),
            ..sample(1, 0)
        }),
        Err(Error::DryRun)
    );
    assert_eq!(pump.clear_fault(), Err(Error::DryRun));
    pump.feedback(sample(5, 0)).unwrap();
    pump.clear_fault().unwrap();
    pump.start().unwrap();
    assert_eq!(
        pump.feedback(Sample {
            pressure_pa: Some(1001),
            ..sample(100_005, 0)
        }),
        Err(Error::Blockage)
    );
    assert!(!pump.controller().running);
    pump.feedback(sample(100_010, 0)).unwrap();
    pump.clear_fault().unwrap();
    pump.start().unwrap();
    for at in [200_010, 300_010, 400_010, 500_010] {
        pump.feedback(sample(at, 0)).unwrap();
        pump.update(at).unwrap();
    }
    pump.feedback(sample(600_010, 0)).unwrap();
    assert_eq!(pump.update(600_010), Err(Error::NoFlow));
    assert!(!pump.controller().running);
}

#[cfg(feature = "background")]
#[test]
fn background_order_and_priority_stop() {
    static CHANNEL: core::Channel = core::Channel::new();
    let mut device = pwm();
    let mut handle = PumpHandle::<Pwm>::new(&CHANNEL);
    handle.set_flow_ml_min(60).unwrap();
    handle.dispense_ml(1).unwrap();
    device.service(&CHANNEL, 10).unwrap();
    assert!(!handle.status().unwrap().running);
    device.service(&CHANNEL, 100).unwrap();
    assert!(handle.status().unwrap().running);
    handle.start().unwrap();
    handle.stop().unwrap();
    device.service(&CHANNEL, 200).unwrap();
    device.service(&CHANNEL, 300).unwrap();
    assert!(!device.controller().running);
}

#[cfg(feature = "runtime")]
#[test]
fn dynamic_commands_use_checked_typed_operations() {
    use Command::*;
    let mut pump = pwm();
    let runtime = pump.runtime();
    assert_eq!(runtime.execute(SetAngle(60)), Err(Error::Unsupported));
    assert_eq!(runtime.execute(MoveSteps(5)), Err(Error::Unsupported));
    runtime.execute(SetFlowMlMin(30)).unwrap();
    assert_eq!(runtime.status().unwrap().target_flow_ml_min, Some(30));
}
