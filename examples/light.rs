//! One program for two unlike light sensors. It does not know which part it has: the board file names it, and
//! `Cargo.toml` brings its driver. The two examples that build this file, `examples/esp32/light-bh1750` and
//! `examples/esp32/light-veml7700`, differ in nothing else.
//!
//! `scripts/emulator.sh light-bh1750 60 "light done"`, and the same with `light-veml7700`.
//!
//! **Only simulated: no real sensor was ever connected.** The emulator has no sensor, so every measurement
//! there ends in the error `Bus`.
#![no_std]
#![no_main]

use auris::{
    Duration, ThreadCx,
    device::{light_sensor::v1::LightSensor, wait},
    println,
};

auris::board!();

#[auris::main(priority = 5, stack = 4096)]
fn measure(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    show(&cx, board.room.in_thread(&cx));
    println!("light done");
    loop {
        cx.sleep(Duration::from_millis(1000));
    }
}

/// Measures three times. It works with every light sensor.
fn show(cx: &ThreadCx, mut room: impl LightSensor) {
    let limits = room.light_limits();
    println!(
        "up to {} lx, one value in about {} ms",
        limits.most.millilux / 1000,
        limits.usual_ms
    );
    for _ in 0..3 {
        match wait(room.measure_light()) {
            Ok(light) => println!("{} mlx, {:?}", light.value.millilux, light.quality),
            Err(error) => println!("no light value: {error:?}"),
        }
        cx.sleep(Duration::from_millis(1000));
    }
}
