//! Tests the board module that is made from boards/unwired.toml. Needs nothing connected to the
//! pins in that file: the chip's own pulls press the buttons, and no device is on the bus. So it does
//! not show that the distance sensor works, or that a voltage is right.
//!
//! `scripts/run.sh board-test 20 "board tests done"`
#![no_std]
#![no_main]

use auris::{
    Deadline, Duration, Priority, Queue, Stack, Thread, ThreadCx,
    embedded_hal::{
        i2c::{Error, ErrorKind, I2c, NoAcknowledgeSource::Address},
        pwm::SetDutyCycle,
    },
    println,
    wiring::{
        AnalogError, Button, ButtonEvent, DistanceError, DistanceSensor, I2cDevice, I2cError,
        OneWireError, Pulse, PulseError, TemperatureError,
    },
};
use auris_chip_esp32::pin::{self, Pin, Pull};

auris::board!();

static STACK: Stack<4096> = Stack::new();
static TEST: Thread = Thread::new("test", Priority::new(5), &STACK, test);

/// Has the second device on the bus. More urgent, so that it comes in between.
static OTHER_STACK: Stack<4096> = Stack::new();
static OTHER: Thread = Thread::new("other", Priority::new(6), &OTHER_STACK, other);
static DEVICE: Queue<I2cDevice, 1> = Queue::new();
static ANSWERS: Queue<u32, 1> = Queue::new();

auris::app!(TEST, OTHER);

const TRIES: u32 = 100;

fn is_missing(error: I2cError) -> bool {
    error.kind() == ErrorKind::NoAcknowledge(Address)
}

/// How many of the tries said, as they should, that no such device is there.
fn missing(cx: &ThreadCx, device: &I2cDevice) -> u32 {
    let mut i2c = device.bus.in_thread(cx);
    let tries = (0..TRIES).map(|_| i2c.write(device.address, &[0]));
    tries.filter(|t| t.is_err_and(is_missing)).count() as u32
}

/// The same through the driver of the sensor.
fn no_sensor(cx: &ThreadCx, sensor: &mut DistanceSensor) -> u32 {
    let tries = (0..TRIES).map(|_| sensor.measure(cx));
    tries
        .filter(|t| matches!(t, Err(DistanceError::Bus(error)) if is_missing(*error)))
        .count() as u32
}

fn other(cx: ThreadCx) -> ! {
    let device = DEVICE.receive(&cx, Deadline::NEVER);
    let found = device.map_or(0, |device| missing(&cx, &device));
    let _ = ANSWERS.send(&cx, found, Deadline::NEVER);
    cx.exit()
}

/// What is really on the pin. A program has no other way to know its number.
fn pin(number: u8) -> Pin {
    Pin::new(number).expect("is in the board file")
}

fn level(number: u8) -> bool {
    pin(number).read()
}

/// Presses a button for 500 ms through the pull of its pin, and says whether the driver reported
/// exactly that, not too early, and as a long press or not.
fn presses(
    cx: &ThreadCx,
    button: &mut Button,
    press: impl Fn(bool),
    debounce_ms: u64,
    is_long: bool,
) -> bool {
    let within = |ms| Deadline::at(cx.now() + Duration::from_millis(ms));
    // It counts only once it was free for the time of bouncing.
    let quiet = button.next(cx, within(100)).is_err();
    let start = cx.now();
    press(true);
    let pressed = button.next(cx, within(200));
    let after = (cx.now() - start).as_micros();
    let long = button.next(cx, within(500));
    press(false);
    let released = button.next(cx, within(200));
    println!("{pressed:?} after {after} us, then {long:?} and {released:?}");
    quiet
        && pressed == Ok(ButtonEvent::Pressed)
        && after >= debounce_ms * 1000
        && long.ok() == is_long.then_some(ButtonEvent::LongPressed)
        && released == Ok(ButtonEvent::Released)
        && !button.is_pressed()
}

fn test(cx: ThreadCx) -> ! {
    let mut failed = 0;
    let mut check = |passed: bool, name: &str| {
        println!("{} {name}", if passed { "pass" } else { "FAIL" });
        failed += u32::from(!passed);
    };
    // Longer than a weak pull needs to charge a pin.
    let settle = || cx.sleep(Duration::from_millis(2));

    let mut board = board::Board::take().expect("only this thread takes the board");
    settle();
    check(board::Board::take().is_none(), "the board is there once");
    check(!level(23), "light is off at first, which is low");
    check(level(25), "pump is off at first, which is high");

    let mut follows = true;
    for on in [true, false, true, false] {
        board.light.set(on);
        board.pump.set(on);
        settle();
        follows &= level(23) == on && level(25) != on;
        follows &= board.light.is_on() == on && board.pump.is_on() == on;
    }
    check(follows, "light and pump switch their pins");
    // Only the two ends, which are steady levels. `pulse-test` measures what is between them.
    let mut steady = !level(26);
    for duty in [u16::MAX, 0, u16::MAX] {
        let Ok(()) = board.fan.set_duty_cycle(duty);
        settle();
        steady &= level(26) == (duty != 0);
    }
    check(
        steady && board.fan.frequency_millihertz() == 1_000_000,
        "the fan is off at first, and all on and all off",
    );
    board.light.set(true);
    board.pump.set(true);
    // The first thing that a panic does.
    pin::outputs_off();
    settle();
    check(
        !level(23) && level(25) && !level(26),
        "a panic switches light, pump and fan off",
    );
    board.pump.set(true);
    drop(board.pump);
    settle();
    check(level(25), "a pump that nobody has is off");

    let start = |on| pin(32).set_pull(if on { Pull::Down } else { Pull::Up });
    check(
        presses(&cx, &mut board.start, start, 50, true),
        "start is pressed, held and let go",
    );
    let stop = |on| pin(33).set_pull(if on { Pull::Up } else { Pull::Down });
    check(
        presses(&cx, &mut board.stop, stop, 20, false),
        "stop is pressed and let go, not long enough for a long press",
    );
    let sent = DEVICE.send(&cx, board.clock, Deadline::NOW).is_ok();
    let mine = no_sensor(&cx, &mut board.level);
    let end = Deadline::at(cx.now() + Duration::from_millis(5000));
    let others = ANSWERS.receive(&cx, end);
    println!("no device in {mine} and {others:?} of {TRIES} tries");
    check(
        sent && mine == TRIES && others == Ok(TRIES),
        "two threads on one bus, and nobody answers",
    );
    // Nothing decides the voltage of an open pin, but the ADC has to answer.
    let voltage = board.battery.measure(&cx);
    println!("open pin of the battery: {voltage:?}");
    check(
        !matches!(voltage, Err(AnalogError::InUse | AnalogError::NoResult)),
        "the ADC reads the pin of the battery",
    );
    let mut pulses = [Pulse::default(); 8];
    let end = cx.now() + Duration::from_millis(20);
    let nothing = board.remote.capture(&cx, &mut pulses, Deadline::at(end));
    check(
        nothing == Err(PulseError::TimedOut) && cx.now() - end < Duration::from_millis(5),
        "a pulse input without a signal gives up in time",
    );
    let room = board.room.measure(&cx);
    check(
        matches!(room, Err(TemperatureError::Bus(OneWireError::NoDevice))),
        "no temperature sensor answers",
    );
    match failed {
        0 => println!("board tests done, all passed"),
        _ => println!("board tests done, FAILED"),
    }
    cx.exit()
}
