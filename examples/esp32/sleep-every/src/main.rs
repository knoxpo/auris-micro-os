//! Measures every 15 minutes, and is in deep sleep otherwise. The last 96 readings, which is one day, survive that.
//!
//! `scripts/run.sh sleep-every 20 "readings"`
#![no_std]
#![no_main]

use auris::{
    Duration, ThreadCx, println,
    sleep::{self, Kept},
};

auris::board!();

/// In millivolts. Survives deep sleep, but no empty battery and no update.
#[auris::kept]
static READINGS: Kept<[u16; 96]> = Kept::new();
#[auris::kept]
static COUNT: Kept<u32> = Kept::new();

#[auris::main(priority = 5, stack = 4096)]
fn sensor(cx: ThreadCx) -> ! {
    let mut board = board::Board::take().expect("only this thread takes the board");
    let mut readings = READINGS.get(&cx).unwrap_or([0; 96]);
    let count = COUNT.get(&cx).unwrap_or(0);
    match board.battery.measure(&cx) {
        Ok(reading) => {
            readings[count as usize % 96] = reading.value.millivolts as u16;
            READINGS.set(&cx, &readings);
            COUNT.set(&cx, &(count + 1));
            println!("{} readings, the last is {:?}", count + 1, reading.value);
        }
        Err(error) => println!("no reading: {error:?}"),
    }
    if sleep::missed() > 0 {
        println!("{} steps were left out", sleep::missed());
    }
    // The device sleeps here, and starts at its top again.
    loop {
        let Err(why) = sleep::now(&cx);
        println!("still awake: {why:?}");
        cx.sleep(Duration::from_millis(1000));
    }
}
