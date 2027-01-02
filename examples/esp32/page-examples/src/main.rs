//! The Rust examples of some pages of the documentation, so that they compile: `sdk/devices.md`,
//! `drivers/serial-lines.md` and `drivers/device-classes.md`. `scripts/page_examples_test.py` checks that every one of them is here, word
//! for word. Nothing here is meant to run.
#![no_std]
#![no_main]
// The pages show code in a thread that owns `cx`. Here it is a reference already.
#![allow(clippy::needless_borrow)]

use core::convert::Infallible;

use auris::{
    Deadline, Duration, ThreadCx, println,
    wiring::{I2cError, OneWireError, PulseError, SpiError},
};

mod device_classes;
mod driver_guides;
mod files;
mod serial_lines;

auris::board!();
auris::storage!();
auris::tree!(storage);

use board::Board;

#[auris::main(priority = 5, stack = 8192)]
fn pages(cx: ThreadCx) -> ! {
    let mut board = Board::take().expect("only this thread takes the board");
    buttons(&cx, &mut board);
    driver_guides::run(&cx, &mut board);
    sensors(&cx, &mut board);
    let Ok(()) = pwm(&mut board);
    println!("{:?}", pulses(&cx, &mut board));
    println!("{:?}", one_wire(&cx, &board));
    println!("{:?}", i2c(&cx, &board));
    println!("{:?}", spi(&cx, &mut board));
    println!("{:?}", serial_lines::ask(&cx, &mut board.uart1));
    println!("{:?}", serial_lines::first_four(&cx, &mut board.uart1));
    println!("{:?}", device_classes::pin(&cx, &mut board));
    println!("{:?}", device_classes::pwm(&cx, &mut board));
    println!("{:?}", device_classes::color(&cx, &mut board));
    println!("{:?}", device_classes::strip(&cx, &mut board));
    println!("{:?}", device_classes::part(&cx, &mut board));
    println!("{:?}", files::again(&cx).map(|_| ()));
    println!("{:?}", files::without_files(&cx, [1; 4], [0; 4]));
    println!("{}", size_of_val(files::COMMANDS));
    println!("{}", size_of_val(files::WITH_TREE));
    device_classes::sensors(&cx, &mut board);
    auris::run_tasks(&cx, |spawner| {
        spawner.spawn(device_classes::blink(board.lamp).unwrap())
    })
}

fn buttons(cx: &ThreadCx, board: &mut Board) {
    use auris::wiring::ButtonEvent;

    if board.bell.next(&cx, Deadline::NEVER) == Ok(ButtonEvent::Pressed) {
        // ...
    }
}

fn sensors(cx: &ThreadCx, board: &mut Board) {
    match board.distance.measure(&cx) {
        Ok(reading) => println!("{} mm", reading.value.millimeters),
        Err(error) => println!("no distance: {error:?}"),
    }

    match board.battery.measure(&cx) {
        Ok(reading) => println!("{} mV", reading.value.millivolts),
        Err(error) => println!("no voltage: {error:?}"),
    }

    match board.room.measure(&cx) {
        Ok(reading) => println!("{} thousandths of a degree", reading.value.millicelsius),
        Err(error) => println!("no temperature: {error:?}"),
    }
}

fn pwm(board: &mut Board) -> Result<(), Infallible> {
    use auris::embedded_hal::pwm::SetDutyCycle;

    board.fan.set_duty_cycle_percent(40)?;
    Ok(())
}

#[rustfmt::skip]
fn pulses(cx: &ThreadCx, board: &mut Board) -> Result<(), PulseError> {
    use auris::wiring::Pulse;

    let mut buffer = [Pulse::default(); 100];
    let deadline = Deadline::at(cx.now() + Duration::from_millis(5000));
    for pulse in board.remote.capture(&cx, &mut buffer, deadline)? {
        println!("{} for {} us", if pulse.high { "high" } else { "low" }, pulse.us());
    }

    let wave = board.speed.measure(&cx, deadline)?;
    println!("{} Hz", wave.millihertz() / 1000);
    Ok(())
}

fn one_wire(cx: &ThreadCx, board: &Board) -> Result<(), OneWireError> {
    use auris::wiring::OneWireSearch;

    let mut search = OneWireSearch::new();
    let mut bus = board.onewire0.in_thread(&cx);
    while let Some(address) = search.next(&mut bus)? {
        println!("{address:?}");
    }
    Ok(())
}

fn i2c(cx: &ThreadCx, board: &Board) -> Result<(), I2cError> {
    use auris::embedded_hal::i2c::I2c;

    let mut i2c = board.clock.bus.in_thread(&cx);
    i2c.write(board.clock.address, &[0])?;
    Ok(())
}

fn spi(cx: &ThreadCx, board: &mut Board) -> Result<(), SpiError> {
    use auris::embedded_hal::spi::SpiDevice;

    let mut spi = board.display.in_thread(&cx);
    let mut answer = [0; 4];
    spi.transfer(&mut answer, &[0x9F])?;
    Ok(())
}
