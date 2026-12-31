//! What goes out next.

use crate::{
    Found,
    buffer::GAP,
    message::{MESSAGES, PAYLOAD, STATE, State},
};

/// One frame to send. After that, [`Buffer::sent`](crate::Buffer::sent) has to hear of it.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// [`STATE`] or [`MESSAGES`].
    pub kind: u8,
    /// How many bytes of `out` go into it.
    pub length: usize,
    /// The bytes that it takes out of the buffer.
    pub(crate) remove: usize,
    /// The number of the message behind it.
    pub(crate) sent: u32,
}

impl Frame {
    /// The bytes that leave the buffer with it.
    pub fn removes(&self) -> usize {
        self.remove
    }
}

/// Puts the next frame into `out`. `None` if there is nothing to say. `read` is [`Buffer::read`].
///
/// It is a state right after the start, before messages if the last state is `old`, and wherever messages were
/// dropped. A message has only the lower half of its number, so the whole one has to come before it.
///
/// [`Buffer::read`]: crate::Buffer::read
pub fn next_frame(
    out: &mut [u8; PAYLOAD],
    build: [u8; 8],
    old: bool,
    mut read: impl FnMut(usize, &mut [u8]) -> Found,
) -> Option<Frame> {
    let found = read(0, out);
    let state = |out: &mut [u8; PAYLOAD], next, remove| {
        let first = !found.told;
        let bytes = State { build, next, first }.to_bytes();
        out[..bytes.len()].copy_from_slice(&bytes);
        Some(Frame {
            kind: STATE,
            length: bytes.len(),
            remove,
            sent: next,
        })
    };
    if found.length == 0 {
        // Without messages, a gap would show only with the next one.
        let is_news = !found.told || found.next != found.sent;
        return is_news.then(|| state(out, found.next, 0)).flatten();
    }
    if found.length == GAP {
        let next = u32::from_le_bytes([out[1], out[2], out[3], out[4]]);
        return state(out, next, GAP);
    }
    if !found.told || old {
        return state(out, found.sent, 0);
    }
    let (mut length, mut count) = (found.length, 1);
    loop {
        let more = read(length, &mut out[length..]).length;
        if more == 0 || more == GAP {
            break;
        }
        (length, count) = (length + more, count + 1);
    }
    Some(Frame {
        kind: MESSAGES,
        length,
        remove: length,
        sent: found.sent.wrapping_add(count),
    })
}
