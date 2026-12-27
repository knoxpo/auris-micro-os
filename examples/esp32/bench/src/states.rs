//! What the bench does when a button is pressed or a sensor is lost. It knows no chip, no thread and
//! no clock, so `scripts/check.sh` tests it on this computer. All times are in milliseconds.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Everything is off. Only a button leaves this state.
    Idle,
    /// Short, quick pulses of the pump light.
    Stimulation,
    /// Long, slow pulses.
    Expression,
    Paused,
    /// A sensor stopped answering in one of the three states before.
    Fault,
    /// Shows each light in turn, so that somebody can check them.
    Maintenance,
}

/// Which lights are on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lights {
    pub status: bool,
    pub pump: bool,
    pub valve: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sensor {
    /// It has answered [`ENOUGH`] times, and still does.
    pub answers: bool,
    in_a_row: u8,
    /// It was there, so the bench stops without it. One that was never there is not missed.
    needed: bool,
}

/// A pin with nothing on it can give a good reading now and then, so one is not enough.
const ENOUGH: u8 = 3;

/// A light cannot say whether it is there. So somebody looks at all three, see [`State::Maintenance`].
#[derive(Clone, Copy, Debug)]
pub struct Bench {
    state: State,
    since: u64,
    /// Where a pause goes back to.
    paused: State,
    action_was_held: bool,
    pub power_button: bool,
    pub action_button: bool,
    pub lights_seen: bool,
    pub liquid_sensor: Sensor,
    pub battery: Sensor,
}

/// How long maintenance shows one light. Each has its turn, and then all are off for once.
const TURN: u64 = 1000;

impl Bench {
    pub const fn new() -> Self {
        let never = Sensor {
            answers: false,
            in_a_row: 0,
            needed: false,
        };
        Self {
            state: State::Idle,
            since: 0,
            paused: State::Stimulation,
            action_was_held: false,
            power_button: false,
            action_button: false,
            lights_seen: false,
            liquid_sensor: never,
            battery: never,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// Which parts answer, in the order of the board file.
    pub fn answers(&self) -> [bool; 7] {
        let lights = self.lights_seen;
        [
            self.power_button,
            self.action_button,
            lights,
            lights,
            lights,
            self.liquid_sensor.answers,
            self.battery.answers,
        ]
    }

    fn go(&mut self, state: State, now: u64) {
        (self.state, self.since) = (state, now);
    }

    /// Stops at once, from every state. Whoever does this also accepts what is missing, so the bench
    /// can start again without it.
    pub fn power_pressed(&mut self, now: u64) {
        for sensor in [&mut self.liquid_sensor, &mut self.battery] {
            sensor.needed = sensor.answers;
        }
        self.go(State::Idle, now);
    }

    pub fn power_held(&mut self, now: u64) {
        self.go(State::Maintenance, now);
    }

    pub fn power_released(&mut self) {
        self.power_button = true;
    }

    /// Pauses. What a short press does waits for the release, so that this comes without it.
    pub fn action_held(&mut self, now: u64) {
        self.action_was_held = true;
        if matches!(self.state, State::Stimulation | State::Expression) {
            self.paused = self.state;
            self.go(State::Paused, now);
        }
    }

    pub fn action_released(&mut self, now: u64) {
        self.action_button = true;
        if core::mem::take(&mut self.action_was_held) {
            return;
        }
        match self.state {
            State::Idle | State::Expression => self.go(State::Stimulation, now),
            State::Stimulation => self.go(State::Expression, now),
            State::Paused => self.go(self.paused, now),
            // Only after every light had its turn.
            State::Maintenance => self.lights_seen |= now - self.since >= 3 * TURN,
            State::Fault => {}
        }
    }

    /// What the lights show now. Call it often: it also notices that a sensor is lost.
    pub fn lights(&mut self, now: u64) -> Lights {
        let lost = |sensor: Sensor| sensor.needed && !sensor.answers;
        let works = matches!(
            self.state,
            State::Stimulation | State::Expression | State::Paused
        );
        if works && (lost(self.liquid_sensor) || lost(self.battery)) {
            self.go(State::Fault, now);
        }
        let time = now - self.since;
        let blink = |on, all| time % all < on;
        let (status, pump, valve) = match self.state {
            State::Idle => (blink(100, 2000), false, false),
            State::Stimulation => (true, blink(300, 600), !blink(300, 600)),
            State::Expression => (true, blink(1000, 1500), !blink(1000, 1500)),
            State::Paused => (blink(500, 1000), false, false),
            State::Fault => (blink(100, 200), false, false),
            State::Maintenance => {
                let turn = time / TURN % 4;
                (turn == 0, turn == 1, turn == 2)
            }
        };
        Lights {
            status,
            pump,
            valve,
        }
    }
}

impl Sensor {
    pub fn measured(&mut self, good: bool) {
        self.in_a_row = if good {
            ENOUGH.min(self.in_a_row + 1)
        } else {
            0
        };
        self.answers = self.in_a_row == ENOUGH;
        self.needed |= self.answers;
    }
}

#[cfg(test)]
mod tests {
    use super::{State::*, *};

    /// Everything that a finger does, 10 ms apart.
    fn tap(bench: &mut Bench, now: &mut u64) {
        *now += 10;
        bench.action_released(*now);
        bench.lights(*now);
    }
    fn hold(bench: &mut Bench, now: &mut u64) {
        *now += 10;
        bench.action_held(*now);
        tap(bench, now);
    }

    fn comes(sensor: &mut Sensor) {
        for _ in 0..ENOUGH {
            sensor.measured(true);
        }
    }

    fn pump_or_valve(bench: &mut Bench, start: u64) -> bool {
        (start..start + 5000).any(|now| {
            let lights = bench.lights(now);
            lights.pump || lights.valve
        })
    }

    #[test]
    fn a_session() {
        let (mut bench, mut now) = (Bench::new(), 0);
        assert!(!pump_or_valve(&mut bench, 0), "nothing before a button");
        now += 5000;
        tap(&mut bench, &mut now);
        assert_eq!(bench.state(), Stimulation);
        assert!(pump_or_valve(&mut bench, now));
        now += 5000;
        tap(&mut bench, &mut now);
        assert_eq!(bench.state(), Expression);
        hold(&mut bench, &mut now);
        assert_eq!(bench.state(), Paused);
        assert!(!pump_or_valve(&mut bench, now));
        now += 5000;
        // A second long press changes nothing.
        hold(&mut bench, &mut now);
        assert_eq!(bench.state(), Paused);
        tap(&mut bench, &mut now);
        assert_eq!(bench.state(), Expression, "goes on with what was paused");
        tap(&mut bench, &mut now);
        assert_eq!(bench.state(), Stimulation);
        bench.power_pressed(now);
        assert_eq!(bench.state(), Idle);
        assert!(!pump_or_valve(&mut bench, now));
    }

    #[test]
    fn pump_and_valve_take_turns() {
        let (mut bench, mut now) = (Bench::new(), 0);
        for (pulse, all) in [(300, 600), (1000, 1500)] {
            tap(&mut bench, &mut now);
            for time in 0..2 * all {
                let lights = bench.lights(now + time);
                assert!(lights.status);
                assert_eq!(lights.pump, time % all < pulse);
                assert_eq!(lights.valve, !lights.pump);
            }
            now += 2 * all;
        }
    }

    #[test]
    fn a_lost_sensor_stops_everything_until_somebody_acts() {
        let sensors: [fn(&mut Bench) -> &mut Sensor; 2] =
            [|bench| &mut bench.liquid_sensor, |bench| &mut bench.battery];
        for sensor in sensors {
            for presses in [1, 2] {
                let (mut bench, mut now) = (Bench::new(), 0);
                comes(sensor(&mut bench));
                for _ in 0..presses {
                    tap(&mut bench, &mut now);
                }
                sensor(&mut bench).measured(false);
                assert!(!pump_or_valve(&mut bench, now));
                assert_eq!(bench.state(), Fault);
                now += 5000;
                // Neither the sensor nor the action button ends it.
                comes(sensor(&mut bench));
                tap(&mut bench, &mut now);
                hold(&mut bench, &mut now);
                assert_eq!(bench.state(), Fault);
                sensor(&mut bench).measured(false);
                bench.power_pressed(now);
                assert_eq!(bench.state(), Idle);
                // From here on without the sensor.
                tap(&mut bench, &mut now);
                assert_eq!(bench.state(), Stimulation);
                // If it comes back, it counts again.
                comes(sensor(&mut bench));
                sensor(&mut bench).measured(false);
                bench.lights(now);
                assert_eq!(bench.state(), Fault);
            }
        }
    }

    #[test]
    fn stray_good_readings_are_no_sensor() {
        let (mut bench, mut now) = (Bench::new(), 0);
        for round in 0..10 {
            bench.power_pressed(now);
            tap(&mut bench, &mut now);
            for good in [true, false, true, true, false] {
                bench.battery.measured(good);
                assert!(!bench.battery.answers);
                bench.lights(now);
                assert_eq!(bench.state(), Stimulation, "round {round}");
            }
        }
        for good in [true, true] {
            bench.battery.measured(good);
            assert!(!bench.battery.answers);
        }
        bench.battery.measured(true);
        assert!(bench.battery.answers);
    }

    #[test]
    fn a_pause_does_not_hide_a_lost_sensor() {
        let (mut bench, mut now) = (Bench::new(), 0);
        comes(&mut bench.battery);
        tap(&mut bench, &mut now);
        hold(&mut bench, &mut now);
        bench.battery.measured(false);
        bench.lights(now);
        assert_eq!(bench.state(), Fault);
    }

    #[test]
    fn works_without_a_sensor_that_was_never_there() {
        let (mut bench, mut now) = (Bench::new(), 0);
        bench.battery.measured(false);
        bench.liquid_sensor.measured(false);
        tap(&mut bench, &mut now);
        assert!(pump_or_valve(&mut bench, now));
        // Lost while nothing runs is no fault, but then it does not start.
        bench.power_pressed(now);
        comes(&mut bench.battery);
        bench.battery.measured(false);
        bench.lights(now);
        assert_eq!(bench.state(), Idle);
        tap(&mut bench, &mut now);
        assert_eq!(bench.state(), Fault);
    }

    #[test]
    fn maintenance_shows_each_light_alone_and_asks_for_it() {
        let (mut bench, mut now) = (Bench::new(), 0);
        tap(&mut bench, &mut now);
        bench.power_pressed(now);
        bench.power_held(now);
        let on = |status, pump, valve| Lights {
            status,
            pump,
            valve,
        };
        for (time, lights) in [
            (0, on(true, false, false)),
            (1000, on(false, true, false)),
            (2999, on(false, false, true)),
            (3000, on(false, false, false)),
            (4000, on(true, false, false)),
        ] {
            assert_eq!(bench.lights(now + time), lights);
        }
        bench.action_released(now + 2999);
        assert!(!bench.lights_seen, "too early to have seen all of them");
        bench.action_released(now + 3000);
        assert!(bench.lights_seen);
        assert_eq!(bench.state(), Maintenance);
        bench.power_pressed(now);
        assert_eq!(bench.state(), Idle);
    }

    #[test]
    fn everything_has_to_answer() {
        let (mut bench, now) = (Bench::new(), 0);
        assert_eq!(bench.answers(), [false; 7]);
        bench.power_pressed(now);
        bench.power_held(now);
        assert_eq!(bench.answers(), [false; 7], "a button has to let go too");
        bench.power_released();
        assert_eq!(bench.answers().iter().filter(|a| **a).count(), 1);
        bench.action_released(now + 3000);
        assert_eq!(bench.answers().iter().filter(|a| **a).count(), 5);
        comes(&mut bench.liquid_sensor);
        assert!(!bench.answers()[6]);
        comes(&mut bench.battery);
        assert_eq!(bench.answers(), [true; 7]);
        bench.liquid_sensor.measured(false);
        assert!(!bench.answers()[5]);
    }
}
