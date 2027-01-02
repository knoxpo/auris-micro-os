//! What goes out on the line, and when it has to be ready.

use core::ops::RangeInclusive;

use auris_device::bit_output::{BitFormat, BitShape};

/// In tenths of a nanosecond.
const STEP_TENTHS: u32 = 3125;
/// Each bit takes this many steps of 312.5 ns, together 1.25 us.
const STEPS: u32 = 4;
/// Every word holds one byte of the program and lasts this long.
pub(crate) const WORD_US: u32 = 10;
/// Words of one piece of the ring.
pub(crate) const PIECE: usize = 30;
/// Pieces of the ring.
pub(crate) const PIECES: usize = 4;
/// Words that the I2S holds itself: 64 in its FIFO, and a few on their way out, which the manual does not
/// count. It reads them long before they are on the line.
const AHEAD: usize = 68;
/// The line is low for so many words first. The pin is connected during that.
const LEAD: usize = 3;

/// The four steps of a bit with this shape. `None` if no number of steps fits.
fn steps(shape: &BitShape) -> Option<u32> {
    let within = |steps: u32, range: &RangeInclusive<u16>| {
        let tenths = steps * STEP_TENTHS;
        tenths >= 10 * u32::from(*range.start()) && tenths <= 10 * u32::from(*range.end())
    };
    let high = (1..STEPS)
        .find(|&high| within(high, &shape.high_ns) && within(STEPS - high, &shape.low_ns))?;
    Some(0xF << (STEPS - high) & 0xF)
}

/// The bytes of one call as the words that the I2S sends: low, the bytes, and low again until the line has
/// rested and the last of it has left the hardware.
#[derive(Clone, Copy, Debug)]
pub struct Stream {
    zero: u32,
    one: u32,
    bytes: usize,
    /// How many pieces there are. All after them are low.
    pieces: usize,
}

impl Stream {
    /// `None` if the hardware cannot send bits of these shapes.
    pub fn new(bytes: usize, format: &BitFormat) -> Option<Self> {
        let rest = usize::from(format.rest_us).div_ceil(WORD_US as usize);
        let words = LEAD + bytes + rest + AHEAD;
        Some(Self {
            zero: steps(&format.zero)?,
            one: steps(&format.one)?,
            bytes,
            pieces: words.div_ceil(PIECE),
        })
    }

    pub const fn pieces(&self) -> usize {
        self.pieces
    }

    /// How long all of it takes.
    pub const fn micros(&self) -> u32 {
        (self.pieces * PIECE) as u32 * WORD_US
    }

    /// The word at this place of this piece. `byte` gives the byte with this number.
    #[inline(always)]
    pub(crate) fn word(&self, piece: usize, place: usize, byte: impl FnOnce(usize) -> u8) -> u32 {
        let at = (piece * PIECE + place).wrapping_sub(LEAD);
        if at >= self.bytes {
            return 0;
        }
        let byte = byte(at);
        let mut word = 0;
        let mut bit = 0x80;
        while bit != 0 {
            word = word << STEPS | if byte & bit != 0 { self.one } else { self.zero };
            bit >>= 1;
        }
        word
    }
}

/// How long after the start the I2S can begin to read this piece, at the earliest. By then it has to be
/// in its place of the ring.
#[inline(always)]
pub(crate) const fn due_us(piece: usize) -> u32 {
    (piece * PIECE).saturating_sub(AHEAD) as u32 * WORD_US
}

#[cfg(test)]
mod tests {
    use std::vec::Vec;

    use super::*;

    fn shape(high_ns: RangeInclusive<u16>, low_ns: RangeInclusive<u16>) -> BitShape {
        BitShape { high_ns, low_ns }
    }
    /// The two datasheets of the WS2812B that disagree.
    fn new(rest_us: u16) -> BitFormat {
        BitFormat {
            zero: shape(220..=380, 580..=1000),
            one: shape(580..=1000, 580..=1000),
            rest_us,
        }
    }
    fn old(rest_us: u16) -> BitFormat {
        BitFormat {
            zero: shape(250..=550, 700..=1000),
            one: shape(700..=1000, 250..=550),
            rest_us,
        }
    }

    /// All words of a stream, piece by piece.
    fn words(stream: &Stream, bytes: &[u8]) -> Vec<u32> {
        (0..stream.pieces())
            .flat_map(|piece| (0..PIECE).map(move |place| (piece, place)))
            .map(|(piece, place)| stream.word(piece, place, |n| bytes[n]))
            .collect()
    }

    /// The levels of the line: high or low, and for how many steps.
    fn levels(words: &[u32]) -> Vec<(bool, u32)> {
        let mut levels: Vec<(bool, u32)> = Vec::new();
        for n in 0..32 * words.len() {
            let high = words[n / 32] << (n % 32) & 1 << 31 != 0;
            match levels.last_mut() {
                Some(last) if last.0 == high => last.1 += 1,
                _ => levels.push((high, 1)),
            }
        }
        levels
    }

    #[test]
    fn every_level_is_inside_the_datasheet() {
        for format in [new(280), old(280)] {
            let bytes: Vec<u8> = (0..=255).chain([0xFF, 0, 0xAA]).collect();
            let stream = Stream::new(bytes.len(), &format).unwrap();
            let levels = levels(&words(&stream, &bytes));
            let (lead, rest) = (levels[0], levels[levels.len() - 1]);
            assert_eq!(lead, (false, 3 * 32));
            assert!(!rest.0 && rest.1 * 3125 > 2_800_000);
            let bits: Vec<bool> = bytes
                .iter()
                .flat_map(|byte| (0..8).rev().map(move |bit| byte >> bit & 1 == 1))
                .collect();
            let pairs: Vec<_> = levels[1..].chunks(2).collect();
            assert_eq!(pairs.len(), bits.len());
            for (n, (pair, bit)) in pairs.iter().zip(bits).enumerate() {
                let shape = if bit { &format.one } else { &format.zero };
                let ns = |steps: u32| (steps * 3125 / 10) as u16;
                assert!(
                    pair[0].0 && shape.high_ns.contains(&ns(pair[0].1)),
                    "bit {n}"
                );
                let last = n + 1 == pairs.len();
                assert!(last || shape.low_ns.contains(&ns(pair[1].1)), "bit {n}");
            }
        }
    }

    #[test]
    fn what_the_hardware_cannot_send_is_refused() {
        let slow = shape(1200..=1400, 1200..=1400);
        let (mut zero, mut one) = (new(280), new(280));
        (zero.zero, one.one) = (slow.clone(), slow);
        assert!(Stream::new(3, &zero).is_none());
        assert!(Stream::new(3, &one).is_none());
    }

    /// When the last piece has been read, the I2S still holds some words. All bytes and the rest have
    /// to be on the line already.
    #[test]
    fn nothing_is_left_in_the_hardware_at_the_end() {
        for bytes in [0, 1, 3, 26, 27, 28, 90, 900, 3000] {
            for rest_us in [0, 50, 280, 1000] {
                let stream = Stream::new(bytes, &new(rest_us)).unwrap();
                let on_the_line = stream.pieces() * PIECE - AHEAD;
                let rest = (on_the_line - LEAD - bytes) as u32 * WORD_US;
                assert!(rest >= u32::from(rest_us), "{bytes} {rest_us}");
            }
        }
        assert!(Stream::new(900, &new(280)).unwrap().micros() <= 10_200);
    }

    /// A piece can be written once the one before it in the same place was read.
    #[test]
    fn there_is_time_to_fill_a_piece() {
        for piece in PIECES..100 {
            let read = (piece - PIECES + 1) * PIECE;
            let slack = (piece * PIECE - read) as u32 * WORD_US;
            assert_eq!(slack, 900);
            assert!(due_us(piece) > due_us(piece - 1));
        }
        assert_eq!(due_us(PIECES), 520);
    }
}
