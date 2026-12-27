//! All drivers of the test bench in one program. Hold the power button to switch it on or off. While
//! it is on, the pump light follows the action button, and holding that one switches the valve light.
//! Once a second it prints the distance and the voltage. Any part can be missing: its line then says so.
//!
//! `scripts/run.sh bench 60`
#![no_std]
#![no_main]

use auris::{
    Deadline, Duration, Priority, Queue, Stack, Thread, ThreadCx, println,
    wiring::{Button, ButtonEvent, DistanceSensor, VoltageInput},
};

auris::board!();

static PANEL_STACK: Stack<4096> = Stack::new();
static PANEL: Thread = Thread::new("panel", Priority::new(6), &PANEL_STACK, panel);
/// Slower and less urgent, so that a sensor never delays a button.
static SENSORS_STACK: Stack<4096> = Stack::new();
static SENSORS: Thread = Thread::new("sensors", Priority::new(5), &SENSORS_STACK, sensors);
static PARTS: Queue<(DistanceSensor, VoltageInput), 1> = Queue::new();

auris::app!(PANEL, SENSORS);

fn panel(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    let _ = PARTS.send(&cx, (board.liquid_sensor, board.battery), Deadline::NOW);
    println!("bench ready");
    loop {
        let power = board.power_button.poll(&cx);
        let action = board.action_button.poll(&cx);
        if power == Some(ButtonEvent::LongPressed) {
            board.status_led.set(!board.status_led.is_on());
        }
        let on = board.status_led.is_on();
        let switch = action == Some(ButtonEvent::LongPressed);
        board.pump.set(on && board.action_button.is_pressed());
        board.valve.set(on && board.valve.is_on() != switch);
        for (name, event) in [("power", power), ("action", action)] {
            if let Some(event) = event {
                println!("{name}: {event:?}");
            }
        }
        cx.sleep(Button::POLL);
    }
}

fn sensors(cx: ThreadCx) -> ! {
    let Ok((mut distance, mut battery)) = PARTS.receive(&cx, Deadline::NEVER) else {
        cx.exit()
    };
    loop {
        match distance.measure(&cx) {
            Ok(reading) => println!("distance: {} mm", reading.value.millimeters),
            Err(error) => println!("no distance: {error:?}"),
        }
        match battery.measure(&cx) {
            Ok(reading) => println!("battery: {:?}", reading.value),
            Err(error) => println!("no voltage: {error:?}"),
        }
        cx.sleep(Duration::from_millis(1000));
    }
}
