//! Bytes that come in while flash is written. Threads stand still then, and only handlers in RAM run.

use auris::{
    Deadline, ThreadCx, println,
    wiring::{Parity, UartError},
};
use auris_boot::Flash;
use auris_chip_esp32::{
    TEST_SECTOR,
    flash::RomFlash,
    pin::Pin,
    timer,
    uart::{self, BUFFER, Config, Lost, Port, hear},
};
use auris_kernel::flash_window;
use auris_kernel_esp32::{flash::WindowedFlash, uart::Uart};

use crate::{TWO, check, within};

/// The bytes that the test sends, by their place.
fn byte(n: usize) -> u8 {
    (n % 251) as u8
}

/// UART1 to receive, and UART2 to send without interrupts, because no thread can sleep in a window.
fn pair(baud: u32) -> (Uart, uart::Uart) {
    let config = Config::new(baud, Parity::None, 1);
    let spare = Pin::new(33).expect("exists");
    let to = Uart::new(Port::One, None, Some(spare), config).expect("nobody has it");
    let from = uart::Uart::new(Port::Two, Some(TWO), None, config).expect("nobody has it");
    hear(Port::One, TWO);
    (to, from)
}

/// Sends so many bytes without a pause, in a window in which only handlers in RAM run. If the
/// handler was not one of them, the hardware would run full after 128 bytes.
fn send_in_window(cx: &ThreadCx, from: &mut uart::Uart, bytes: usize) -> bool {
    let limit = 2 * from.config().time_us(bytes as u32) + 1_000;
    flash_window(cx, || {
        let end = timer::now() + limit;
        let mut sent = 0;
        while sent < bytes && timer::now() < end {
            sent += from.send(&[byte(sent)]);
        }
        while !from.is_sent() && timer::now() < end {}
        sent == bytes && from.is_sent()
    })
}

/// Whether exactly these bytes come next.
fn receives(cx: &ThreadCx, to: &mut Uart, range: core::ops::Range<usize>) -> bool {
    let mut next = range.start;
    let mut some = [0; 64];
    while next < range.end {
        let most = some.len().min(range.end - next);
        match to.read(cx, &mut some[..most], within(cx, 50)) {
            Ok(count)
                if some[..count]
                    .iter()
                    .enumerate()
                    .all(|(n, b)| *b == byte(next + n)) =>
            {
                next += count;
            }
            other => {
                println!("{other:?} at byte {next}");
                return false;
            }
        }
    }
    true
}

pub fn run(cx: &ThreadCx) {
    let quiet = |to: &mut Uart| to.read(cx, &mut [0], within(cx, 20)) == Err(UartError::TimedOut);

    let (mut to, mut from) = pair(115_200);
    // 35 ms without a thread, longer than an erase of the flash.
    let sent = send_in_window(cx, &mut from, 400);
    check(
        sent && receives(cx, &mut to, 0..400) && quiet(&mut to),
        "at 115,200 baud, no byte is lost in a long flash window",
    );

    // SAFETY: nothing else uses flash commands, and the windows keep handlers in flash waiting.
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    let bytes: [u8; 126] = core::array::from_fn(byte);
    let (mut right, mut shortest) = (true, u64::MAX);
    for _ in 0..5 {
        right &= from.send(&bytes) == bytes.len();
        let start = timer::now();
        right &= flash.erase_sector(TEST_SECTOR.start).is_ok();
        shortest = shortest.min(timer::now() - start);
        right &= receives(cx, &mut to, 0..bytes.len());
    }
    println!("the shortest erase took {shortest} us");
    check(
        right && shortest > 2_000 && quiet(&mut to),
        "no byte is lost while flash is really erased",
    );
    drop((to, from));

    let (mut to, mut from) = pair(921_600);
    let sent = send_in_window(cx, &mut from, 2_000);
    let first = receives(cx, &mut to, 0..BUFFER);
    let lost = to.read(cx, &mut [0], Deadline::NOW);
    println!("then {lost:?}");
    let missing = Lost {
        buffer_full: (2_000 - BUFFER) as u32,
        ..Lost::default()
    };
    check(
        sent && first && lost == Err(UartError::Lost(missing)) && quiet(&mut to),
        "at 921,600 baud, a full buffer is reported, with the number of bytes",
    );
    // The place of the gap is right too: what comes later is behind it.
    let sent = from.send(&[byte(7)]) == 1;
    check(
        sent && receives(cx, &mut to, 7..8),
        "and the port goes on after it",
    );
}
