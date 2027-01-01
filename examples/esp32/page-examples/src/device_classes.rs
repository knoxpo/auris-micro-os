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

pub fn color(cx: &ThreadCx, board: &mut Board) -> Result<(), Error> {
    use auris::device::light::v1::{Color, Rgb};

    let mut mood = board.mood.in_thread(&cx);
    wait(mood.set_color(Rgb::new(255, 80, 0)))?;
    signal(&cx, &mut mood)?;
    Ok(())
}

pub fn strip(cx: &ThreadCx, board: &mut Board) -> Result<(), Error> {
    use auris::device::light::v1::{Lights, Rgb};

    let mut shelf = board.shelf.in_thread(&cx);
    wait(shelf.fill(Rgb::new(40, 20, 0)))?;
    wait(shelf.write(10, &[Rgb::new(0, 0, 255); 5]))?;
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

/// No board of this program has a light sensor, so this is only compiled. `examples/light.rs` runs it.
#[allow(dead_code)]
mod light_sensor {
    use auris::println;

    use auris::device::{light_sensor::v1::LightSensor, wait};

    fn show(mut room: impl LightSensor) {
        match wait(room.measure_light()) {
            Ok(light) => println!("{} mlx, {:?}", light.value.millilux, light.quality),
            Err(error) => println!("no light value: {error:?}"),
        }
    }
}

pub fn sensors(cx: &ThreadCx, board: &mut Board) {
    use auris::device::{distance::v1::DistanceSensor, temperature::v1::TemperatureSensor};

    fn show(mut room: impl TemperatureSensor, mut door: impl DistanceSensor) {
        match wait(room.measure_temperature()) {
            Ok(found) => println!(
                "{} thousandths of a degree, {:?}",
                found.value.millicelsius, found.quality
            ),
            Err(error) => println!("no temperature: {error:?}"),
        }
        match wait(door.measure_distance()) {
            Ok(found) => println!("{} mm", found.value.millimeters),
            Err(error) => println!("no distance: {error:?}"),
        }
    }

    show(board.room.in_thread(&cx), board.distance.in_thread(&cx));
}
