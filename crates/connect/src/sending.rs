//! What waits to be sent to one phone.

use auris_protocol::{Frames, MAX_FRAME, limits};
use embassy_futures::select::{Either, select};
use embassy_time::{Duration, Instant, Timer};

use crate::Frame;

/// How long one frame may wait for the Bluetooth host to take it.
pub const LIMIT: Duration = Duration::from_millis(limits::SEND_MS as u64);
/// Until the next try, if the host has no memory for a packet.
const AGAIN: Duration = Duration::from_millis(10);

/// One message, and how much of it has gone.
pub struct Outbox<const N: usize> {
    bytes: [u8; N],
    /// 0 if there is no message.
    length: usize,
    /// How many frames have gone.
    sent: usize,
    /// What one frame can hold. It stays the same for all frames of a message.
    room: usize,
}

impl<const N: usize> Outbox<N> {
    const fn new() -> Self {
        Self {
            bytes: [0; N],
            length: 0,
            sent: 0,
            room: 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    pub fn put(&mut self, message: &[u8]) {
        self.bytes[..message.len()].copy_from_slice(message);
        self.length = message.len();
        self.sent = 0;
    }

    /// `write` puts a message at the start of the bytes that it gets, and gives it back.
    pub fn write<E>(
        &mut self,
        write: impl for<'b> FnOnce(&'b mut [u8]) -> Result<Option<&'b [u8]>, E>,
    ) -> Result<bool, E> {
        self.sent = 0;
        self.length = write(&mut self.bytes)?.map_or(0, <[u8]>::len).min(N);
        Ok(self.length > 0)
    }

    /// The next frame. `None` if all have gone, and then this is empty.
    fn frame(&mut self, room: usize) -> Option<Frame> {
        if self.sent == 0 {
            self.room = room;
        }
        let mut out = [0; MAX_FRAME];
        let frame = Frames::new(&self.bytes[..self.length], self.room).and_then(|mut frames| {
            for _ in 0..self.sent {
                frames.next(&mut out)?;
            }
            Frame::from_slice(frames.next(&mut out)?).ok()
        });
        if frame.is_none() {
            self.length = 0;
        }
        frame
    }
}

/// Which value of the service it goes out with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Reply,
    Telemetry,
}

/// The phone takes nothing any more.
#[derive(Debug, PartialEq, Eq)]
pub struct Stuck;

pub struct Sending {
    pub reply: Outbox<{ limits::MESSAGE }>,
    pub telemetry: Outbox<{ limits::TELEMETRY }>,
    /// Since when the next frame waits.
    since: Option<Instant>,
}

impl Sending {
    pub const fn new() -> Self {
        Self {
            reply: Outbox::new(),
            telemetry: Outbox::new(),
            since: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.reply.is_empty() && self.telemetry.is_empty()
    }

    /// Sends everything, the reply first. If it is given up, the next call goes on with the same frame.
    /// `room` says what one frame can hold. `notify` says whether the phone has subscribed.
    pub async fn send(
        &mut self,
        room: impl Fn() -> usize,
        notify: impl AsyncFn(Line, &Frame) -> Result<bool, ()>,
    ) -> Result<(), Stuck> {
        loop {
            let (line, frame) = if let Some(frame) = self.reply.frame(room()) {
                (Line::Reply, frame)
            } else if let Some(frame) = self.telemetry.frame(room()) {
                (Line::Telemetry, frame)
            } else {
                return Ok(());
            };
            let end = *self.since.get_or_insert_with(Instant::now) + LIMIT;
            let subscribed = loop {
                match select(notify(line, &frame), Timer::at(end)).await {
                    Either::First(Ok(subscribed)) => break subscribed,
                    // The host has no memory for a packet, or the phone has just gone.
                    Either::First(Err(())) if Instant::now() < end => Timer::after(AGAIN).await,
                    _ => return Err(Stuck),
                }
            };
            self.since = None;
            match (line, subscribed) {
                (Line::Reply, true) => self.reply.sent += 1,
                (Line::Telemetry, true) => self.telemetry.sent += 1,
                // Nobody listens, so the rest is of no use either.
                (Line::Reply, false) => self.reply.length = 0,
                (Line::Telemetry, false) => self.telemetry.length = 0,
            }
        }
    }
}
