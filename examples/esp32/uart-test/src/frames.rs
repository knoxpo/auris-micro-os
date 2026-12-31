//! Every byte at several speeds and in every frame, and what happens if the two sides do not agree.

use auris::{
    Deadline, Duration, ThreadCx, println,
    wiring::{Parity, UartError},
};
use auris_chip_esp32::{
    pin::Pin,
    timer,
    uart::{self, Config, Port, hear},
};
use auris_kernel_esp32::uart::Uart;

use crate::{ONE, TWO, check, within};

/// Both ports, and each hears the other.
fn pair(one: Config, two: Config) -> (Uart, Uart) {
    // An input would take its pin away from the other port. So both get another pin, and then
    // only listen to that of the other.
    let spare = Pin::new(33).expect("exists");
    let first = Uart::new(Port::One, Some(ONE), Some(spare), one).expect("nobody has it");
    let second = Uart::new(Port::Two, Some(TWO), Some(spare), two).expect("nobody has it");
    hear(Port::One, TWO);
    hear(Port::Two, ONE);
    (first, second)
}

pub fn run(cx: &ThreadCx) {
    let usual = Config::new(115_200, Parity::None, 1);
    let (one, two) = pair(usual, usual);
    check(
        Uart::new(Port::One, None, Some(ONE), usual).is_none(),
        "a port belongs to one",
    );
    drop((one, two));

    let every: [u8; 256] = core::array::from_fn(|n| n as u8);
    for baud in [300, 9_600, 115_200, 921_600] {
        for (parity, stop_bits) in [
            (Parity::None, 1),
            (Parity::None, 2),
            (Parity::Even, 1),
            (Parity::Even, 2),
            (Parity::Odd, 1),
            (Parity::Odd, 2),
        ] {
            // At 300 baud, all of them take 10 seconds, so that is once.
            let bytes = match (baud, parity, stop_bits) {
                (300, Parity::Even, 2) => &every[..],
                (300, ..) => &every[0x78..0x88],
                _ => &every[..],
            };
            let config = Config::new(baud, parity, stop_bits);
            let (mut one, mut two) = pair(config, config);
            println!("{baud} baud, parity {parity:?}, {stop_bits} stop bits");
            let (right, in_time) = arrives(cx, &mut one, &mut two, &config, bytes);
            let (back, back_in_time) = arrives(cx, &mut two, &mut one, &config, &every[..16]);
            check(right && back, "every byte arrives, in both directions");
            check(in_time && back_in_time, "they take the right time");
        }
    }
    show_the_end();
    nothing_old(cx);
    disagree(cx);
}

/// A port that ends while it still has bytes to send. The next user must not send any of them, although
/// a reset does not empty the hardware completely.
fn nothing_old(cx: &ThreadCx) {
    let config = Config::new(9_600, Parity::None, 1);
    let mut right = true;
    for left in [1, 2, 3, 20, 64, 126] {
        let (mut one, mut two) = pair(config, config);
        for uart in [&mut one, &mut two] {
            right &= uart.write(cx, &[0xEE; 126][..left], Deadline::NOW).is_ok();
        }
        drop((one, two));
        let (mut one, mut two) = pair(config, config);
        let text = b"only new bytes";
        right &= arrives(cx, &mut one, &mut two, &config, text).0;
        right &= arrives(cx, &mut two, &mut one, &config, text).0;
    }
    check(right, "what an earlier user did not send never comes out");
}

/// Prints what the sender does when it reports the end of a byte, because the manual does not give the
/// order. This decides nothing: `flush` has to work either way.
fn show_the_end() {
    let config = Config::new(300, Parity::None, 2);
    let mut uart = uart::Uart::new(Port::One, Some(ONE), None, config).expect("nobody has it");
    let end = timer::now() + 2 * config.time_us(1);
    uart.send(b"U");
    let state = loop {
        match uart.end_and_state() {
            (true, state) => break Some(state),
            _ if timer::now() > end => break None,
            _ => {}
        }
    };
    let reported = timer::now();
    while !uart.is_sent() && timer::now() < end {}
    let after = timer::now() - reported;
    println!("state {state:?} at the reported end, idle {after} us later");
    check(
        state.is_some() && uart.is_sent(),
        "the end of a byte is reported",
    );
}

/// Sends these bytes from one to the other. Returns whether they arrived, and whether that took the
/// right time. The time shows if the frame is as long as it should be: the receiver does not notice a
/// missing second stop bit.
fn arrives(
    cx: &ThreadCx,
    from: &mut Uart,
    to: &mut Uart,
    config: &Config,
    bytes: &[u8],
) -> (bool, bool) {
    let time = config.time_us(bytes.len() as u32);
    let deadline = Deadline::at(cx.now() + Duration::from_micros(2 * time + 100_000));
    let start = cx.now();
    let sent = from
        .write(cx, bytes, deadline)
        .and_then(|()| from.flush(cx, deadline));
    let took = (cx.now() - start).as_micros();
    let (mut got, mut count) = ([0; 256], 0);
    while count < bytes.len() {
        match to.read(cx, &mut got[count..bytes.len()], deadline) {
            Ok(more) => count += more,
            Err(error) => {
                println!("{error:?} after {count} bytes");
                return (false, false);
            }
        }
    }
    // The thread needs a moment to wake up, and the first bit waits for the clock of the sender.
    let in_time = (time - time / 100..=time + time / 100 + 300).contains(&took);
    if !in_time {
        println!("took {took} us instead of {time} us");
    }
    // Nothing may come after them.
    let quiet = to.read(cx, &mut [0], within(cx, 10)) == Err(UartError::TimedOut);
    (sent.is_ok() && quiet && got[..count] == *bytes, in_time)
}

/// Sends a text to a port with other settings. Returns whether at least so many damaged bytes were
/// reported, and how many bytes were handed out as good.
fn damaged(cx: &ThreadCx, one: Config, two: Config, least: u32) -> (bool, usize) {
    let (mut from, mut to) = pair(one, two);
    let sent = from.write(cx, b"0123456789abcdef", within(cx, 1_000));
    let (mut reported, mut good) = (0, 0);
    loop {
        match to.read(cx, &mut [0; 32], within(cx, 100)) {
            Ok(count) => good += count,
            Err(UartError::Lost(lost)) => reported += lost.damaged,
            Err(_) => break,
        }
    }
    println!("{reported} damaged and {good} good bytes");
    (sent.is_ok() && reported >= least, good)
}

fn disagree(cx: &ThreadCx) {
    let config = |baud, parity| Config::new(baud, parity, 1);
    let (reported, good) = damaged(
        cx,
        config(9_600, Parity::Even),
        config(9_600, Parity::Odd),
        16,
    );
    check(
        reported && good == 0,
        "with the wrong parity, every byte is reported and none handed out",
    );
    let (reported, _) = damaged(
        cx,
        config(9_600, Parity::None),
        config(19_200, Parity::None),
        1,
    );
    check(reported, "the wrong speed is noticed");
}
