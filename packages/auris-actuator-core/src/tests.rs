use crate::*;

#[test]
fn active_brake_is_monitored_until_disabled() {
    struct Bridge {
        active: bool,
        fault: core::cell::Cell<bool>,
    }
    impl Drive for Bridge {
        capabilities!(Brake);
        fn start(&mut self) -> Result<()> {
            self.active = true;
            Ok(())
        }
        fn stop(&mut self) -> Result<()> {
            self.active = false;
            Ok(())
        }
        fn check_fault(&mut self) -> Result<()> {
            if self.fault.get() {
                Err(Error::Fault)
            } else {
                Ok(())
            }
        }
    }
    impl Brake for Bridge {
        fn brake(&mut self) -> Result<()> {
            self.active = true;
            Ok(())
        }
    }
    let mut motor = Motion::new(Bridge {
        active: false,
        fault: false.into(),
    });
    motor.execute(Command::Start).unwrap();
    motor.execute(Command::Brake).unwrap();
    assert!(motor.status().braking);
    assert!(!motor.status().running);
    assert!(matches!(motor.controller_mut(), Err(Error::Busy)));
    motor.update(10).unwrap();
    assert!(motor.controller().active);
    motor.controller().fault.set(true);
    assert_eq!(motor.update(20), Err(Error::Fault));
    assert!(!motor.controller().active);
    assert!(!motor.status().braking);
    assert_eq!(motor.execute(Command::Start), Err(Error::Fault));
    motor.controller().fault.set(false);
    motor.execute(Command::ClearFault).unwrap();
    motor.execute(Command::Brake).unwrap();
    motor.execute(Command::Start).unwrap();
    assert!(!motor.status().braking);
    motor.execute(Command::Brake).unwrap();
    motor.stop().unwrap();
    assert!(!motor.status().braking);
    assert!(!motor.controller().active);
}

#[derive(Default)]
struct Axis {
    enabled: bool,
    edges: u32,
    high: bool,
    fault: bool,
    reversed: bool,
}
impl Drive for Axis {
    capabilities!(Stepper, Reversible);
    fn start(&mut self) -> Result<()> {
        self.enabled = true;
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        self.enabled = false;
        Ok(())
    }
    fn check_fault(&mut self) -> Result<()> {
        if self.fault {
            Err(Error::Stall)
        } else {
            Ok(())
        }
    }
}
impl Reversible for Axis {
    fn reverse(&mut self) -> Result<()> {
        self.reversed = !self.reversed;
        Ok(())
    }
}
impl Stepper for Axis {
    fn pulse(&mut self, high: bool) -> Result<()> {
        assert!(self.enabled);
        assert_ne!(high, self.high);
        self.high = high;
        self.edges += 1;
        Ok(())
    }
}

#[test]
fn counted_pulses_obey_setup_direction_and_stop_low() {
    let mut axis = Motion::new(Axis::default());
    axis.execute(Command::SetStepRate(500)).unwrap();
    axis.execute(Command::Reverse).unwrap();
    axis.execute(Command::MoveSteps(3)).unwrap();
    assert_eq!(axis.execute(Command::Reverse), Err(Error::Busy));
    assert!(matches!(axis.controller_mut(), Err(Error::Busy)));
    axis.update(100).unwrap();
    axis.update(102).unwrap();
    assert_eq!(axis.controller().edges, 0);
    for i in 0..6 {
        axis.update(103 + i * 1000).unwrap();
        assert_eq!(axis.controller().edges, u32::try_from(i + 1).unwrap());
    }
    assert!(!axis.controller().enabled);
    assert!(!axis.controller().high);
    assert_eq!(axis.status().position_steps, -3);
    assert_eq!(axis.next_edge_us(), None);
    axis.execute(Command::Start).unwrap();
    axis.update(10_000).unwrap();
    axis.update(10_003).unwrap();
    axis.stop().unwrap();
    assert_eq!(axis.controller().edges, 8);
    assert!(!axis.controller().high);
}

#[test]
fn acceleration_ramps_up_then_brakes() {
    let mut axis = Motion::new(Axis::default());
    axis.execute(Command::SetStepRate(120)).unwrap();
    axis.execute(Command::SetAcceleration(100)).unwrap();
    axis.execute(Command::MoveSteps(24)).unwrap();
    let start = axis.rate();
    let mut max = start;
    axis.update(0).unwrap();
    while let Some(due) = axis.next_edge_us() {
        axis.update(due).unwrap();
        max = max.max(axis.rate());
    }
    assert!(max > start);
    assert!(axis.rate() < max);
    assert_eq!(axis.status().position_steps, 24);
}

#[test]
fn missed_deadline_and_faults_prevent_restart() {
    let mut axis = Motion::new(Axis::default());
    axis.execute(Command::Start).unwrap();
    axis.update(0).unwrap();
    assert_eq!(axis.update(50_000), Err(Error::Timing));
    assert_eq!(axis.controller().edges, 0);
    assert_eq!(axis.execute(Command::Start), Err(Error::Timing));
    axis.controller_mut().unwrap().fault = true;
    assert_eq!(axis.execute(Command::ClearFault), Err(Error::Stall));
    axis.controller_mut().unwrap().fault = false;
    axis.execute(Command::ClearFault).unwrap();
    assert!(!axis.status().running);
    axis.execute(Command::Start).unwrap();
    axis.update(4000).unwrap();
    assert_eq!(axis.update(1000), Err(Error::Timing));
}

#[test]
fn unsupported_and_invalid_requests_do_not_change_hardware() {
    let mut axis = Motion::new(Axis::default());
    assert_eq!(axis.execute(Command::SetSpeed(42)), Err(Error::Unsupported));
    assert_eq!(
        axis.execute(Command::MoveSteps(0)),
        Err(Error::InvalidValue)
    );
    assert_eq!(
        axis.execute(Command::SetStepRate(0)),
        Err(Error::InvalidValue)
    );
    assert_eq!(
        axis.execute(Command::SetStepRate(100_001)),
        Err(Error::InvalidValue)
    );
    assert_eq!(axis.controller().edges, 0);
    assert!(!axis.controller().enabled);
}

#[cfg(feature = "background")]
#[test]
fn stop_discards_even_a_full_queue() {
    static CHANNEL: Channel = Channel::new();
    let mut handle = Handle::<Axis, false>::new(&CHANNEL);
    for _ in 0..8 {
        handle.start().unwrap();
    }
    assert_eq!(handle.start(), Err(Error::QueueFull));
    handle.stop().unwrap();
    assert_eq!(handle.start(), Err(Error::Busy));
    for expected in [Some(Command::Stop), None] {
        CHANNEL
            .service(|command| {
                assert_eq!(command, expected);
                (Status::default(), Ok(()))
            })
            .unwrap();
    }
    handle.start().unwrap();
    assert_eq!(handle.clear_fault(), Err(Error::InvalidValue));
    CHANNEL
        .service(|cmd| {
            assert_eq!(cmd, Some(Command::Start));
            (
                Status {
                    fault: Some(Error::Stall),
                    ..Status::default()
                },
                Err(Error::Stall),
            )
        })
        .unwrap_err();
    assert_eq!(handle.start(), Err(Error::Stall));
    assert_eq!(handle.status().unwrap().last_error, Some(Error::Stall));
    assert_eq!(handle.status().unwrap().last_error, None);
    handle.clear_fault().unwrap();
}
