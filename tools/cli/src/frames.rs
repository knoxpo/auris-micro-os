//! Takes the frames of `auris-link` out of what a program prints on the same line.

use std::{
    mem,
    time::{Duration, Instant},
};

use auris_link::Receiver;
use auris_shell::MAX_FRAME;

/// The rest of a frame does not come any more after this long.
const QUIET: Duration = Duration::from_millis(1000);
/// The rest of a frame that had begun before the cable was opened is there after this long.
const REST: Duration = Duration::from_millis(250);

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
///
/// Somebody can open the cable in the middle of a frame. So the first bytes wait until it is clear what they
/// are. The first zero byte either ends that frame, and then they are no text, or starts one. A program that
/// prints a zero byte of its own there loses what it printed before that, which is less than a frame.
pub struct Splitter {
    /// What came before the first zero byte, and when the first of it came, while that is not clear.
    first: Option<(Vec<u8>, Option<Instant>)>,
    /// What came since the last zero byte, if that can still be a frame.
    frame: Option<Vec<u8>>,
    last: Option<Instant>,
}

impl Default for Splitter {
    fn default() -> Self {
        Self {
            first: Some((Vec::new(), None)),
            frame: None,
            last: None,
        }
    }
}

impl Splitter {
    pub fn take(&mut self, bytes: &[u8], pieces: &mut Vec<Piece>) {
        if bytes.is_empty() {
            // Only if nothing is there. A busy computer can be late, although the rest has arrived long ago.
            if let Some((_, Some(since))) = self.first
                && self.frame.is_none()
                && since.elapsed() > REST
            {
                self.first_is_text(pieces);
            }
            if self.last.is_some_and(|last| last.elapsed() > QUIET) {
                self.end(pieces);
            }
            return;
        }
        self.last = Some(Instant::now());
        let mut text = Vec::new();
        for &byte in bytes {
            if let Some((first, since)) = &mut self.first {
                match &self.frame {
                    None if byte != 0 => {
                        since.get_or_insert_with(Instant::now);
                        first.push(byte);
                        // No frame is that long.
                        if first.len() > MAX_FRAME {
                            self.first_is_text(pieces);
                        }
                        continue;
                    }
                    None => {}
                    // Another zero, or no version in the second place: the zero before was an end.
                    Some(frame) if byte == 0 || frame.len() == 1 && byte != 1 => self.first = None,
                    Some(frame) if frame.len() == 1 => self.first_is_text(pieces),
                    Some(_) => {}
                }
            }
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

    fn first_is_text(&mut self, pieces: &mut Vec<Piece>) {
        if let Some((first, _)) = self.first.take()
            && !first.is_empty()
        {
            pieces.push(Piece::Text(first));
        }
    }

    /// Nobody sends any more, so this is no frame.
    fn end(&mut self, pieces: &mut Vec<Piece>) {
        if let Some(rest) = self.frame.take() {
            // The rest of a frame comes at once. So a zero byte with nothing behind it was an end.
            self.first = None;
            if rest.len() == 1 {
                pieces.push(Piece::Text(rest));
            }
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
    use std::thread::sleep;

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
        // Zero bytes of the program itself hide nothing, once a frame was there.
        let zeros = split(&[&one[..], b"a\0bcd\0\0efg\n"].concat(), 1);
        assert_eq!(zeros, (b"abcdefg\n".to_vec(), 1));
    }

    /// `auris shell` can open the cable at any moment, also while the log sends a frame.
    #[test]
    fn the_rest_of_a_frame_from_before_is_no_text() {
        let (one, two) = (frame(146), frame(147));
        for at in 1..one.len() {
            let text = [&one[at..], b"running\n", &two, b"after\n"].concat();
            let next = [&one[at..], &two, b"after\n"].concat();
            for step in [1, 2, 3, 7, text.len()] {
                let expected = (b"running\nafter\n".to_vec(), 1);
                assert_eq!(split(&text, step), expected, "{at}, {step}");
                let expected = (b"after\n".to_vec(), 1);
                assert_eq!(split(&next, step), expected, "{at}, {step}");
            }
        }
    }

    #[test]
    fn the_rest_of_a_frame_is_no_text_if_nothing_follows() {
        let mut splitter = Splitter::default();
        let mut pieces = Vec::new();
        splitter.take(b"3*\0", &mut pieces);
        sleep(QUIET + Duration::from_millis(10));
        splitter.take(b"", &mut pieces);
        splitter.take(b"", &mut pieces);
        assert_eq!(pieces, []);
        splitter.take(b"after\n", &mut pieces);
        assert_eq!(pieces, [Piece::Text(b"after\n".to_vec())]);
    }

    /// Without any frame, the text comes after a moment, or as soon as it is longer than a frame.
    #[test]
    fn text_does_not_wait_for_a_frame() {
        let mut splitter = Splitter::default();
        let mut pieces = Vec::new();
        splitter.take(b"running", &mut pieces);
        splitter.take(b"", &mut pieces);
        assert_eq!(pieces, []);
        sleep(REST + Duration::from_millis(10));
        splitter.take(b"", &mut pieces);
        splitter.take(b" on", &mut pieces);
        let expected = [&b"running"[..], b" on"].map(|text| Piece::Text(text.to_vec()));
        assert_eq!(pieces, expected);

        let long = [b'x'; MAX_FRAME + 5];
        assert_eq!(split(&long, 3), (long.to_vec(), 0));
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
