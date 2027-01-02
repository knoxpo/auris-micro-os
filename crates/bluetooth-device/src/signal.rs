//! Asks the controller how strong the signal of a phone is.

use core::convert::Infallible;

use auris_bluetooth::{ConnHandle, ReadRssi};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex, signal::Signal};
use trouble_host::{Controller, PacketPool, Stack};

/// One question at a time, for all phones. Each has a number, because the program can give one up, and its answer
/// still comes.
pub(crate) struct Signals {
    turn: Mutex<NoopRawMutex, u32>,
    question: Signal<NoopRawMutex, (u32, ConnHandle)>,
    answer: Signal<NoopRawMutex, (u32, Option<i8>)>,
}

impl Signals {
    pub const fn new() -> Self {
        Self {
            turn: Mutex::new(0),
            question: Signal::new(),
            answer: Signal::new(),
        }
    }

    pub async fn ask(&self, phone: ConnHandle) -> Option<i8> {
        let mut number = self.turn.lock().await;
        *number = number.wrapping_add(1);
        self.question.signal((*number, phone));
        loop {
            let (of, signal) = self.answer.wait().await;
            if of == *number {
                return signal;
            }
        }
    }

    /// Passes the questions on, and never ends.
    pub async fn answer<C: Controller, P: PacketPool>(
        &self,
        stack: &Stack<'_, C, P>,
    ) -> Infallible {
        loop {
            let (number, phone) = self.question.wait().await;
            // It fails if the phone has gone.
            let answer = stack.command(ReadRssi::new(phone)).await;
            self.answer
                .signal((number, answer.ok().and_then(|answer| known(answer.rssi))));
        }
    }
}

/// Bluetooth has the number 127 for "not known". The ESP32 has said 0 right after a phone had connected, and no
/// packet arrives that strong.
fn known(signal: i8) -> Option<i8> {
    (signal != 0 && signal != 127).then_some(signal)
}
