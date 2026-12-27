//! Pins without wires: an output is read back, and an input follows its own pulls.

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use auris_chip_esp32::{
    interrupt::Source,
    pin::{Edge, Output, Pin, Pull, outputs_off, take_edges},
};
use auris_runtime_esp32::{interrupt, interrupt::Level, println};

use crate::{check, wait_us};

/// All that are free on this board, without those that decide how the chip starts. 34 to 39
/// have no pulls, so they cannot be tested without wires.
const FREE: [u8; 15] = [4, 13, 14, 16, 17, 18, 19, 21, 22, 23, 25, 26, 27, 32, 33];
/// One for each of the two groups.
const WATCHED: [u8; 2] = [21, 33];

static EDGES: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];

fn on_edge() {
    let edges = take_edges();
    for (count, number) in EDGES.iter().zip(WATCHED) {
        count.fetch_add((edges >> number) as u32 & 1, Relaxed);
    }
}

fn pin(number: u8) -> Pin {
    Pin::new(number).expect("only names pins that exist")
}

/// Long enough for a weak pull to charge a pin.
fn settled(pin: Pin) -> bool {
    wait_us(50);
    pin.read()
}

pub fn run() {
    let mut wrong_output = 0u32;
    let mut wrong_pull = 0u32;
    for pin in FREE.map(pin) {
        let mut output = true;
        for high in [true, false, true] {
            pin.output(high);
            output &= settled(pin) == high;
            pin.set(!high);
            output &= settled(pin) != high;
        }
        // The output stays low from now on, so a pull can only win if it is really off.
        pin.output(false);
        pin.input(Pull::Up);
        let up = settled(pin);
        pin.input(Pull::Down);
        let down = !settled(pin);
        pin.set(true);
        let still_down = !settled(pin);
        pin.input(Pull::Up);
        let up_again = settled(pin);
        pin.input(Pull::None);
        let pull = up && down && still_down && up_again;
        if !output || !pull {
            println!("pin {}: output {output}, pulls {pull}", pin.number());
        }
        wrong_output += u32::from(!output);
        wrong_pull += u32::from(!pull);
    }
    check(wrong_output == 0, "15 pins as outputs, read back");
    check(
        wrong_pull == 0,
        "the same pins as inputs with pull-up and pull-down",
    );

    // One in each of the two groups. Both are free, and nothing else here is an `Output`.
    let mut right = true;
    for pin in WATCHED.map(pin) {
        for off in [false, true] {
            drop(Output::new(pin, off));
            pin.set(!off);
            outputs_off();
            right &= settled(pin) == off;
            pin.output(!off);
            outputs_off();
            right &= settled(pin) != off;
        }
        pin.input(Pull::None);
    }
    check(
        right,
        "outputs go off together, and no pin that is something else by now",
    );

    interrupt::connect(Source::PINS, Level::One, on_edge);
    let mut right = true;
    for (count, number) in EDGES.iter().zip(WATCHED) {
        let pin = pin(number);
        pin.output(false);
        for (edge, up, down) in [
            (Edge::Rising, 1, 0),
            (Edge::Falling, 0, 1),
            (Edge::Both, 1, 1),
        ] {
            pin.watch(Some(edge));
            for _ in 0..10 {
                let before = count.load(Relaxed);
                pin.set(true);
                wait_us(5);
                let after_up = count.load(Relaxed);
                pin.set(false);
                wait_us(5);
                right &= after_up - before == up && count.load(Relaxed) - after_up == down;
            }
        }
        // An input too, by its pulls.
        pin.input(Pull::Down);
        wait_us(50);
        pin.watch(Some(Edge::Rising));
        let before = count.load(Relaxed);
        pin.input(Pull::Up);
        wait_us(50);
        right &= count.load(Relaxed) > before;
        pin.watch(None);
        let before = count.load(Relaxed);
        pin.input(Pull::Down);
        wait_us(50);
        pin.input(Pull::Up);
        wait_us(50);
        right &= count.load(Relaxed) == before;
        pin.input(Pull::None);
    }
    println!(
        "edges seen: {:?}",
        EDGES.each_ref().map(|count| count.load(Relaxed))
    );
    check(right, "rising, falling and both edges interrupt");
}
