//! Takes the frames of `auris-link` out of what a program prints on the same line.

use std::{
    mem,
    time::{Duration, Instant},
};

use auris_link::Receiver;
use auris_shell::MAX_FRAME;

/// The rest of a frame does not come any more after this long.
const QUIET: Duration = Duration::from_millis(1000);

#[derive(Debug, PartialEq, Eq)]
pub enum Piece {
    Text(Vec<u8>),
    /// What was between two zero bytes. Nobody has checked it.
    Frame(Vec<u8>),
}

/// Takes the frames out of the text of the program. The device puts each frame into its send buffer at
/// once, so no text is inside of one.
///
/// The second byte of a frame is always 1, which is no text. So a zero byte that belongs to no frame
/// hides nothing. Behind a frame that was cut, up to one frame of text can be missing.
#[derive(Default)]
pub struct Splitter {
    /// What came since the last zero byte, if that can still be a frame.
    frame: Option<Vec<u8>>,
    last: Option<Instant>,
}

impl Splitter {
    pub fn take(&mut self, bytes: &[u8], pieces: &mut Vec<Piece>) {
        if bytes.is_empty() {
            if self.last.is_some_and(|last| last.elapsed() > QUIET) {
                self.end(pieces);
            }
            return;
        }
        self.last = Some(Instant::now());
        let mut text = Vec::new();
        for &byte in bytes {
            match &mut self.frame {
                None if byte == 0 => self.frame = Some(Vec::new()),
                None => text.push(byte),
                Some(frame) if byte == 0 => {
                    // Two zeros in a row: the second one can start a frame.
                    if !frame.is_empty() {
                        if !text.is_empty() {
                            pieces.push(Piece::Text(mem::take(&mut text)));
                        }
                        let frame = mem::take(frame);
                        // The end of a good one. Otherwise the zero can be the start of the next.
                        if is_whole(&frame) {
                            self.frame = None;
                        }
                        pieces.push(Piece::Frame(frame));
                    }
                }
                Some(frame) => {
                    frame.push(byte);
                    if frame.len() == 2 && byte != 1 {
                        text.append(frame);
                        self.frame = None;
                    } else if frame.len() > MAX_FRAME {
                        self.frame = None;
                    }
                }
            }
        }
        if !text.is_empty() {
            pieces.push(Piece::Text(text));
        }
    }

    /// Nobody sends any more, so this is no frame.
    fn end(&mut self, pieces: &mut Vec<Piece>) {
        if let Some(rest) = self.frame.take()
            && rest.len() == 1
        {
            pieces.push(Piece::Text(rest));
        }
    }
}

fn is_whole(frame: &[u8]) -> bool {
    let mut receiver = Receiver::<{ MAX_FRAME + 2 }>::new();
    frame.iter().for_each(|&byte| _ = receiver.take(byte));
    receiver.take(0).is_some()
}

#[cfg(test)]
mod tests {
    use auris_link::encode;

    use super::*;

    fn split(bytes: &[u8], step: usize) -> (Vec<u8>, usize) {
        let mut splitter = Splitter::default();
        let mut pieces = Vec::new();
        for part in bytes.chunks(step) {
            splitter.take(part, &mut pieces);
        }
        let mut text = Vec::new();
        let mut whole = 0;
        for piece in pieces {
            match piece {
                Piece::Text(more) => text.extend(more),
                Piece::Frame(frame) => whole += usize::from(is_whole(&frame)),
            }
        }
        (text, whole)
    }

    fn frame(kind: u8) -> Vec<u8> {
        let mut buffer = [0; 64];
        let bytes = encode(&mut buffer, kind, 7, |to| to.put(b"a\0b text"));
        bytes.unwrap().to_vec()
    }

    #[test]
    fn frames_come_out_of_the_text() {
        let (one, two) = (frame(146), frame(147));
        let all = [&b"before\n"[..], &one, &two, b"between\n", &one, b"after\n"].concat();
        for step in [1, 2, 3, 7, all.len()] {
            let expected = (b"before\nbetween\nafter\n".to_vec(), 3);
            assert_eq!(split(&all, step), expected, "{step}");
        }
        // Zero bytes of the program itself hide nothing.
        let zeros = split(b"a\0bcd\0\0efg\n", 1);
        assert_eq!(zeros, (b"abcdefg\n".to_vec(), 0));
    }

    /// Whatever happens to one frame, the next one and the text a little later are there.
    #[test]
    fn a_spoiled_frame_hides_no_other() {
        let good = frame(146);
        let text = "0123456789\n".repeat(20);
        for at in 0..good.len() {
            let mut spoiled = Vec::new();
            for bit in 0..8 {
                let mut changed = good.clone();
                changed[at] ^= 1 << bit;
                spoiled.push(changed);
            }
            spoiled.push(good[..at].to_vec());
            spoiled.push([&good[..at], &good[at + 1..]].concat());
            spoiled.push([&good[..at], &good[at..=at], &good[at..]].concat());
            for bytes in spoiled {
                let next = [&bytes[..], &good].concat();
                assert!(split(&next, 5).1 >= 1, "{at}: {bytes:?}");
                let all = [&bytes[..], text.as_bytes(), &good].concat();
                let (seen, whole) = split(&all, 5);
                assert!(whole >= 1, "{at}: {bytes:?}");
                let seen = String::from_utf8_lossy(&seen).into_owned();
                assert!(seen.ends_with(&text[MAX_FRAME + 11..]), "{at}: {seen}");
            }
        }
    }
}
