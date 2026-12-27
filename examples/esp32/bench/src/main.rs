//! The test bench: buttons, lights, distance sensor and battery voltage together, named only through
//! the board module. Any part can be missing: its line says so, and the others go on. Only GPIO34
//! always needs its resistor to ground. It prints `bench: ok` once every device has answered.
//! docs/bench.md has the wiring and how to use it.
//!
//! It is a test of the operating system. The pump and the valve are lights.
//!
//! `scripts/run.sh bench 120 "bench: ok"`
#![no_std]
#![no_main]

mod states;

use auris::{
    Deadline, Duration, Mutex, Priority, Queue, Stack, Thread, ThreadCx, println,
    wiring::{
        AnalogError, Button, ButtonEvent, Distance, DistanceError, DistanceSensor, NoDistance,
        Reading, Voltage, VoltageInput,
    },
};
use states::Bench;

auris::board!();

static PANEL_STACK: Stack<4096> = Stack::new();
static PANEL: Thread = Thread::new("panel", Priority::new(7), &PANEL_STACK, panel);
/// Less urgent, so that a sensor never delays a button. Each has its own thread, so that neither waits
/// for the other.
static LEVEL_STACK: Stack<4096> = Stack::new();
static LEVEL: Thread = Thread::new("level", Priority::new(5), &LEVEL_STACK, level);
static VOLTS_STACK: Stack<4096> = Stack::new();
static VOLTS: Thread = Thread::new("volts", Priority::new(5), &VOLTS_STACK, volts);
/// The only one that prints, because it has to wait for the serial port.
static PRINT_STACK: Stack<4096> = Stack::new();
static PRINT: Thread = Thread::new("print", Priority::new(3), &PRINT_STACK, print);

auris::app!(PANEL, LEVEL, VOLTS, PRINT);

static LIQUID_SENSOR: Queue<DistanceSensor, 1> = Queue::new();
static BATTERY: Queue<VoltageInput, 1> = Queue::new();
static SHARED: Mutex<Shared> = Mutex::new(Shared {
    bench: Bench::new(),
    distance: None,
    voltage: None,
});

/// What the threads share. Each holds it only for a moment.
#[derive(Clone, Copy)]
struct Shared {
    bench: Bench,
    distance: Option<Result<Reading<Distance>, DistanceError>>,
    voltage: Option<Result<Reading<Voltage>, AnalogError>>,
}

/// Less than this is not taken for a battery. An open pin can have any voltage, also more.
const LOWEST_BATTERY_MV: u32 = 2500;
const PRINT_EVERY: Duration = Duration::from_millis(5000);

fn shared<T>(cx: &ThreadCx, use_it: impl FnOnce(&mut Shared) -> T) -> T {
    let shared = SHARED.lock(cx, Deadline::NEVER);
    use_it(&mut shared.expect("there is no deadline"))
}

/// Has the board, and is the only one that switches a light.
fn panel(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    let _ = LIQUID_SENSOR.send(&cx, board.liquid_sensor, Deadline::NOW);
    let _ = BATTERY.send(&cx, board.battery, Deadline::NOW);
    loop {
        let action = board.action_button.poll(&cx);
        let power = board.power_button.poll(&cx);
        let now = cx.now().as_micros() / 1000;
        let lights = shared(&cx, |Shared { bench, .. }| {
            match action {
                Some(ButtonEvent::LongPressed) => bench.action_held(now),
                Some(ButtonEvent::Released) => bench.action_released(now),
                Some(ButtonEvent::Pressed) | None => {}
            }
            // After the other one, so that stopping wins.
            match power {
                Some(ButtonEvent::Pressed) => bench.power_pressed(now),
                Some(ButtonEvent::LongPressed) => bench.power_held(now),
                Some(ButtonEvent::Released) => bench.power_released(),
                None => {}
            }
            bench.lights(now)
        });
        board.status_led.set(lights.status);
        board.pump.set(lights.pump);
        board.valve.set(lights.valve);
        cx.sleep(Button::POLL);
    }
}

fn level(cx: ThreadCx) -> ! {
    let Ok(mut sensor) = LIQUID_SENSOR.receive(&cx, Deadline::NEVER) else {
        cx.exit()
    };
    loop {
        let distance = sensor.measure(&cx);
        // With nothing in reach, the sensor still answers.
        let answers = match distance {
            Ok(_) => true,
            Err(DistanceError::NoDistance(reason)) => reason != NoDistance::Fault,
            Err(_) => false,
        };
        shared(&cx, |shared| {
            shared.distance = Some(distance);
            shared.bench.liquid_sensor.measured(answers);
        });
        cx.sleep(Duration::from_millis(500));
    }
}

fn volts(cx: ThreadCx) -> ! {
    let Ok(mut battery) = BATTERY.receive(&cx, Deadline::NEVER) else {
        cx.exit()
    };
    loop {
        let voltage = battery.measure(&cx);
        let answers = voltage.is_ok_and(|v| v.value.millivolts >= LOWEST_BATTERY_MV);
        shared(&cx, |shared| {
            shared.voltage = Some(voltage);
            shared.bench.battery.measured(answers);
        });
        cx.sleep(Duration::from_millis(1000));
    }
}

/// Prints every new state, and all devices when one of them comes or goes, and now and then.
fn print(cx: ThreadCx) -> ! {
    // Until both sensors have been asked.
    while shared(&cx, |s| s.distance.is_none() || s.voltage.is_none()) {
        cx.sleep(Duration::from_millis(10));
    }
    let (mut state, mut answers, mut next) = (None, None, cx.now());
    loop {
        let shared = shared(&cx, |shared| *shared);
        let bench = &shared.bench;
        if state != Some(bench.state()) {
            state = Some(bench.state());
            println!("state: {:?}", bench.state());
        }
        if answers != Some(bench.answers()) || cx.now() >= next {
            answers = Some(bench.answers());
            next = cx.now() + PRINT_EVERY;
            print_devices(&shared);
        }
        cx.sleep(Duration::from_millis(50));
    }
}

fn print_devices(shared: &Shared) {
    let bench = &shared.bench;
    for (name, answers) in [
        ("power_button", bench.power_button),
        ("action_button", bench.action_button),
    ] {
        match answers {
            true => println!("{name}: ok"),
            false => println!("{name}: missing until you press it and let it go"),
        }
    }
    for name in ["status_led", "pump", "valve"] {
        match bench.lights_seen {
            true => println!("{name}: ok, you have seen it"),
            false => println!("{name}: missing until you confirm it in maintenance"),
        }
    }
    let ok = |answers| if answers { "ok" } else { "missing" };
    let sensor = ok(bench.liquid_sensor.answers);
    match shared.distance {
        Some(Ok(reading)) => println!("liquid_sensor: {sensor}, {} mm", reading.value.millimeters),
        Some(Err(error)) => println!("liquid_sensor: {sensor}, {error:?}"),
        None => {}
    }
    let battery = ok(bench.battery.answers);
    match shared.voltage {
        Some(Ok(reading)) => println!("battery: {battery}, {} mV", reading.value.millivolts),
        Some(Err(error)) => println!("battery: {battery}, {error:?}"),
        None => {}
    }
    let missing = bench.answers().iter().filter(|answers| !**answers).count();
    match missing {
        0 => println!("bench: ok"),
        _ => println!("bench: {missing} of 7 missing"),
    }
}
