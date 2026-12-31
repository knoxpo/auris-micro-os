//! The examples of `drivers/use-a-driver.md`, and of the guides to create and port a driver. The drivers themselves
//! are in `examples/packages`.

use auris::{Duration, ThreadCx, println};

use crate::board::Board;

use auris::device::{light_sensor::v1::LightSensor, wait};

fn show(mut porch: impl LightSensor) {
    match wait(porch.measure_light()) {
        Ok(light) => println!("{} mlx, {:?}", light.value.millilux, light.quality),
        Err(error) => println!("no light value: {error:?}"),
    }
}

pub fn run(cx: &ThreadCx, board: &mut Board) {
    show(board.porch.in_thread(&cx));
    climate(cx, board);
    window(cx, board);
}

fn climate(cx: &ThreadCx, board: &mut Board) {
    use auris::wiring::ThreadClock;
    use auris_sht3x::Sht3x;

    let mut clock = ThreadClock::new(&cx);
    let mut climate = Sht3x::new(board.climate.bus.in_thread(&cx), board.climate.address);
    match climate.measure(&mut clock) {
        Ok(reading) => println!("{} thousandths of a degree", reading.millicelsius),
        Err(error) => println!("no reading: {error:?}"),
    }
}

fn window(cx: &ThreadCx, board: &mut Board) {
    use acme_lumen::lumen::LumenSensor;

    let mut sensor = LumenSensor::new(board.window.bus.in_thread(&cx), board.window.address);
    if sensor.start().is_ok() {
        cx.sleep(Duration::from_millis(50));
        println!("{:?}", sensor.read_lux());
    }
}
