//! Sorts what arrives on the line into frames and typed text.

use crate::frame::{Frame, Receiver};

/// What the line brought.
pub enum Input<'a> {
    /// A whole and undamaged one.
    Frame(Frame<'a>),
    /// A byte that somebody typed, or that looks like it.
    Text(u8),
    /// The text broke off here: a frame begins, or something got lost. What came before is not a whole
    /// line, and must not become one with what comes next.
    Cut,
}

/// The one reader of the line. `N` is the size of the longest frame, as for [`Receiver`].
///
/// After a zero byte, everything counts as part of a frame, until a whole one has ended. So the
/// contents of a damaged or cut frame never pass for text. If the rest of it never comes, the caller
/// notices the silence, and [`quiet`](Self::quiet) goes back to text.
///
/// Each frame is found that a [`Receiver`] alone would find, whatever text is around it.
#[derive(Default)]
pub struct Reader<const N: usize> {
    receiver: Receiver<N>,
    in_frame: bool,
}

impl<const N: usize> Reader<N> {
    pub const fn new() -> Self {
        Self {
            receiver: Receiver::new(),
            in_frame: false,
        }
    }

    /// Takes the next byte.
    pub fn take(&mut self, byte: u8) -> Option<Input<'_>> {
        let was_text = !self.in_frame;
        if let Some(frame) = self.receiver.take(byte) {
            self.in_frame = false;
            return Some(Input::Frame(frame));
        }
        if !is_typed(byte) {
            self.in_frame = true;
            return was_text.then_some(Input::Cut);
        }
        was_text.then_some(Input::Text(byte))
    }

    /// Nothing has come for a while, so nobody is in the middle of a frame.
    pub fn quiet(&mut self) {
        self.in_frame = false;
    }

    /// The driver has lost input, or got a damaged byte. What follows may be the rest of a frame whose
    /// start is gone, so none of it is text before the next frame or silence.
    pub fn lost(&mut self) -> Option<Input<'static>> {
        let was_text = !core::mem::replace(&mut self.in_frame, true);
        was_text.then_some(Input::Cut)
    }
}

/// Whether a terminal sends this byte for a key that a prompt may know. The others are zero bytes and
/// what a frame has inside: its second byte is always 1, so one that has lost its first zero shows
/// itself there.
fn is_typed(byte: u8) -> bool {
    const CTRL_C: u8 = 3;
    const CTRL_L: u8 = 12;
    const ESCAPE: u8 = 27;
    byte >= b' ' || matches!(byte, CTRL_C | 8 | b'\t' | b'\n' | CTRL_L | b'\r' | ESCAPE)
}
