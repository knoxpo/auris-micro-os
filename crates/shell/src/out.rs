//! What a command prints.

use core::fmt;

use auris_link::{Writer, encode};

use crate::message::{MAX_OUTPUT, REPLY, Reply};

/// Sends one frame, or a piece of text that has room in the send buffer at once.
pub type Send<'a> = &'a mut dyn FnMut(&[u8]);

/// Not for a reply that only a shell with signatures sends.
pub fn reply(reply: &Reply, number: u16, send: Send) {
    frame(reply.kind(), number, &|to| reply.write_common(to), send);
}

/// Sends one frame.
pub fn frame(kind: u8, number: u16, write: &dyn Fn(&mut Writer), send: Send) {
    let mut buffer = [0; REPLY];
    if let Ok(bytes) = encode(&mut buffer, kind, number, write) {
        send(bytes);
    }
}

/// Takes what a command prints, with `write!` and `writeln!`. It goes to whoever has sent the command.
///
/// It takes any amount, and never fails. Once 113 bytes have come together, it sends them, and waits
/// until the serial line has room.
pub struct Out<'a> {
    send: Send<'a>,
    /// The number of the command, if it came in a frame. Otherwise this is a terminal.
    number: Option<u16>,
    /// How much was sent, which starts again at 0 after 65,535.
    sent: u16,
    text: [u8; MAX_OUTPUT],
    length: usize,
}

impl<'a> Out<'a> {
    pub(crate) fn new(send: Send<'a>, number: Option<u16>) -> Self {
        Self {
            send,
            number,
            sent: 0,
            text: [0; MAX_OUTPUT],
            length: 0,
        }
    }

    fn put(&mut self, byte: u8) {
        if self.length == MAX_OUTPUT {
            self.flush();
        }
        self.text[self.length] = byte;
        self.length += 1;
    }

    fn flush(&mut self) {
        let text = &self.text[..core::mem::take(&mut self.length)];
        if text.is_empty() {
            return;
        }
        match self.number {
            Some(number) => {
                let at = self.sent;
                reply(&Reply::Output { at, text }, number, self.send);
            }
            None => (self.send)(text),
        }
        self.sent = self.sent.wrapping_add(text.len() as u16);
    }

    /// The command runs from now on. So the computer waits for its end, however long that takes.
    pub(crate) fn start(&mut self) {
        if let Some(number) = self.number {
            reply(&Reply::Started, number, self.send);
        }
    }

    /// Sends the rest, and returns how much it was in all.
    pub(crate) fn end(mut self) -> u16 {
        self.flush();
        self.sent
    }
}

impl fmt::Write for Out<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for byte in text.bytes() {
            // A terminal goes only down at a line feed.
            if byte == b'\n' && self.number.is_none() {
                self.put(b'\r');
            }
            self.put(byte);
        }
        Ok(())
    }
}
