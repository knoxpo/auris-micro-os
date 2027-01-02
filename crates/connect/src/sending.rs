//! What waits to be sent to one phone.

use auris_protocol::{Characteristic, Connection, Frames, MAX_FRAME, SEAL_END, SEAL_START, limits};
use embassy_futures::select::{Either, select};
use embassy_time::{Duration, Instant, Timer};
use zeroize::Zeroize;

use crate::Frame;

/// How long one frame may wait for the Bluetooth host to take it.
pub const LIMIT: Duration = Duration::from_millis(limits::SEND_MS as u64);
/// Until the next try, if the host has no memory for a packet.
const AGAIN: Duration = Duration::from_millis(10);

/// One message, and how much of it has gone. It is sealed right when it comes in here. There is one place for each
/// characteristic, so the messages leave in the order in which they were sealed.
pub struct Outbox<const N: usize> {
    bytes: [u8; N],
    /// 0 if there is no message.
    length: usize,
    /// How many frames have gone.
    sent: usize,
    /// What one frame can hold. It stays the same for all frames of a message.
    room: usize,
    is_sealed: bool,
    /// It is sealed, and the phone does not listen now. Without it, the phone would miss a counter later.
    is_held: bool,
}

impl<const N: usize> Outbox<N> {
    const fn new() -> Self {
        Self {
            bytes: [0; N],
            length: 0,
            sent: 0,
            room: 0,
            is_sealed: false,
            is_held: false,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    pub fn is_held(&self) -> bool {
        self.is_held
    }

    /// The phone listens again. It gets the whole message once more.
    pub fn release(&mut self) {
        self.is_held = false;
    }

    /// Overwrites the message, and forgets it.
    pub fn clear(&mut self) {
        self.bytes.zeroize();
        self.length = 0;
        self.is_held = false;
    }

    /// `write` puts a message at the start of the bytes that it gets, and gives it back. After the proof, it is sealed
    /// here. **Nothing goes out any other way.** If the phone does not listen, it is not sealed, and nothing is sent.
    /// Says whether there was a message.
    ///
    /// If sealing fails, the connection has ended: [`Connection::has_ended`].
    pub fn write<E>(
        &mut self,
        connection: &mut Connection,
        on: Characteristic,
        listens: bool,
        write: impl for<'b> FnOnce(&mut Connection, &'b mut [u8]) -> Result<Option<&'b [u8]>, E>,
    ) -> Result<bool, E> {
        self.length = 0;
        self.sent = 0;
        self.is_held = false;
        self.is_sealed = connection.is_sealed();
        let (start, end) = match self.is_sealed {
            true => (SEAL_START, SEAL_END),
            false => (0, 0),
        };
        let room = N - start - end;
        let written = write(connection, &mut self.bytes[start..][..room])?;
        let length = written.map_or(0, <[u8]>::len).min(room);
        if length == 0 {
            return Ok(false);
        }
        let whole = &mut self.bytes[..start + length + end];
        if !listens {
            whole.zeroize();
        } else if !self.is_sealed || connection.seal_in_place(on, whole).is_ok() {
            self.length = whole.len();
        } else {
            whole.zeroize();
        }
        Ok(true)
    }

    /// The next frame. `None` if all have gone, and then this is empty.
    fn frame(&mut self, room: usize) -> Option<Frame> {
        if self.is_held {
            return None;
        }
        if self.sent == 0 {
            self.room = room;
        }
        let mut out = [0; MAX_FRAME];
        let cut = match self.is_sealed {
            true => Frames::sealed,
            false => Frames::new,
        };
        let frame = cut(&self.bytes[..self.length], self.room).and_then(|mut frames| {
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

/// Why the connection has to end.
#[derive(Debug, PartialEq, Eq)]
pub enum Failed {
    /// The phone takes nothing any more.
    Stuck,
    /// A sealed reply is lost, because the phone does not listen any more. It could not open the next one.
    Lost,
}

pub struct Sending {
    pub reply: Outbox<{ limits::MESSAGE }>,
    pub telemetry: Outbox<{ SEAL_START + limits::TELEMETRY + SEAL_END }>,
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
        self.reply.is_empty() && (self.telemetry.is_empty() || self.telemetry.is_held())
    }

    pub fn clear(&mut self) {
        self.reply.clear();
        self.telemetry.clear();
    }

    /// Sends everything, the reply first. If it is given up, the next call goes on with the same frame.
    /// `room` says what one frame can hold. `notify` says whether the phone has subscribed.
    pub async fn send(
        &mut self,
        room: impl Fn() -> usize,
        notify: impl AsyncFn(Line, &Frame) -> Result<bool, ()>,
    ) -> Result<(), Failed> {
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
                    _ => return Err(Failed::Stuck),
                }
            };
            self.since = None;
            match (line, subscribed) {
                (Line::Reply, true) => self.reply.sent += 1,
                (Line::Telemetry, true) => self.telemetry.sent += 1,
                (Line::Reply, false) if self.reply.is_sealed => return Err(Failed::Lost),
                (Line::Telemetry, false) if self.telemetry.is_sealed => {
                    self.telemetry.sent = 0;
                    self.telemetry.is_held = true;
                }
                // Nobody listens, so the rest is of no use either.
                (Line::Reply, false) => self.reply.length = 0,
                (Line::Telemetry, false) => self.telemetry.length = 0,
            }
        }
    }
}
