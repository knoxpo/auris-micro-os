//! Commands to the radio, for tests of other drivers beside it.

use auris::{Deadline, Duration, ThreadCx};
use auris_kernel_esp32::flash::WindowedFlash;
use auris_radio_esp32::Radio;

fn within(cx: &ThreadCx, ms: u64) -> Deadline {
    Deadline::at(cx.now() + Duration::from_millis(ms))
}

const RESET: u16 = 0x0C03;
const SET_EVENT_MASK: u16 = 0x0C01;
const SET_ADVERTISING: u16 = 0x2006;
const SET_ADVERTISING_DATA: u16 = 0x2008;
const ENABLE_ADVERTISING: u16 = 0x200A;
const SET_SCAN: u16 = 0x200B;
const ENABLE_SCAN: u16 = 0x200C;

const COMMAND: u8 = 1;
pub const EVENT: u8 = 4;
const COMMAND_COMPLETE: u8 = 0x0E;
pub const LE_EVENT: u8 = 0x3E;

/// Sends a command and waits for its answer.
fn command(cx: &ThreadCx, radio: &Radio, code: u16, values: &[u8]) {
    let limit = within(cx, 1000);
    let mut packet = [0; 64];
    let [low, high] = code.to_le_bytes();
    packet[..4].copy_from_slice(&[COMMAND, low, high, values.len() as u8]);
    packet[4..][..values.len()].copy_from_slice(values);
    if let Err(error) = radio.send(cx, &packet[..4 + values.len()], limit) {
        panic!("command {code:#06x} was not sent: {error:?}");
    }
    loop {
        let Ok(answer) = radio.receive(cx, limit) else {
            panic!("no answer to command {code:#06x}");
        };
        if let [EVENT, COMMAND_COMPLETE, _, _, l, h, status, ..] = &*answer
            && [*l, *h] == [low, high]
        {
            assert!(*status == 0, "command {code:#06x} failed: {status:#04x}");
            return;
        }
    }
}

/// Every 20 ms on all three channels, which is as often as the standard allows.
pub fn advertise(cx: &ThreadCx, radio: &Radio, on: bool) {
    if on {
        let interval = 32_u16.to_le_bytes();
        let mut values = [0; 15];
        values[..2].copy_from_slice(&interval);
        values[2..4].copy_from_slice(&interval);
        values[13] = 7;
        command(cx, radio, SET_ADVERTISING, &values);
        let data = b"\x0A\x02\x01\x04\x06\x09Auris";
        let mut values = [0; 32];
        values[..data.len()].copy_from_slice(data);
        command(cx, radio, SET_ADVERTISING_DATA, &values);
    }
    command(cx, radio, ENABLE_ADVERTISING, &[u8::from(on)]);
}

/// Listens all the time, and reports each packet.
pub fn listen(cx: &ThreadCx, radio: &Radio, on: bool) {
    if on {
        command(cx, radio, SET_SCAN, &[0, 32, 0, 32, 0, 0, 0]);
    }
    command(cx, radio, ENABLE_SCAN, &[u8::from(on), 0]);
}

/// Starts it, with the events of Bluetooth LE on.
///
/// # Panics
/// If it does not start.
pub fn start(cx: &ThreadCx, flash: &mut WindowedFlash) -> Radio {
    let radio = match Radio::start(cx, flash) {
        Ok((radio, _)) => radio,
        Err(error) => panic!("the radio did not start: {error:?}"),
    };
    command(cx, &radio, RESET, &[]);
    // The default, and Bluetooth LE events, which it leaves out.
    let mask = 0x2000_1FFF_FFFF_FFFF_u64.to_le_bytes();
    command(cx, &radio, SET_EVENT_MASK, &mask);
    radio
}
