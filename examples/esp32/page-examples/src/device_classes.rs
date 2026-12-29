//! The examples of `drivers/device-classes.md`.

use auris::wiring::PwmOutput;
use auris::{Duration, ThreadCx, println};

use crate::board::Board;

use auris::device::{Error, light::v1::Light, wait};

fn signal(cx: &ThreadCx, mut lamp: impl Light) -> Result<(), Error> {
    for _ in 0..3 {
        wait(lamp.turn(true))?;
        cx.sleep(Duration::from_millis(200));
        wait(lamp.turn(false))?;
        cx.sleep(Duration::from_millis(200));
    }
    Ok(())
}

pub fn pin(cx: &ThreadCx, board: &mut Board) -> Result<(), Error> {
    signal(&cx, board.light.in_thread(&cx))?;

    match wait(board.light.in_thread(&cx).turn(true)) {
        Ok(()) => println!("on"),
        Err(error) => println!("nobody knows what the light shows: {error:?}"),
    }
    Ok(())
}

pub fn pwm(cx: &ThreadCx, output: PwmOutput) -> Result<(), Error> {
    struct Lamp {
        lamp: PwmOutput,
    }
    let board = Lamp { lamp: output };

    use auris::device::light::v1::{Brightness, Dim};
    use auris_pwm_led::{Bind, Options, PwmLed};

    let mut lamp = PwmLed::new(Bind { output: board.lamp }, (), Options {});
    wait(lamp.set_brightness(Brightness::percent(20)))?;
    signal(&cx, &mut lamp)?;
    Ok(())
}
