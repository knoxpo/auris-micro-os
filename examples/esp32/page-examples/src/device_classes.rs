//! The examples of `drivers/device-classes.md`.

use auris::{Duration, ThreadCx, println};

use crate::board::{self, Board};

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

pub fn pwm(cx: &ThreadCx, board: &mut Board) -> Result<(), Error> {
    use auris::device::light::v1::{Brightness, Dim};

    let mut lamp = board.lamp.in_thread(&cx);
    wait(lamp.set_brightness(Brightness::percent(20)))?;
    signal(&cx, &mut lamp)?;
    Ok(())
}

pub fn part(cx: &ThreadCx, board: &mut Board) -> Result<(), Error> {
    let mut part: board::lamp::Part = board.lamp.part_in_thread(&cx);
    signal(&cx, &mut part)?;
    Ok(())
}

#[auris::task]
pub async fn blink(mut lamp: board::lamp::Device) {
    let mut lamp = lamp.in_task();
    let done = lamp.turn(true).await;
    println!("{done:?}");
}
