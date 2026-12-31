//! The one reader, with text and frames in every mixture.

use auris_link::{Input, Reader, Receiver, encode, room};

#[derive(Debug, PartialEq, Eq, Clone)]
enum Got {
    Frame(u8, u16, Vec<u8>),
    /// Text up to the next frame, cut or silence.
    Text(Vec<u8>),
    Cut,
}

/// A line with one reader, which hears of silence and lost input.
struct Line {
    reader: Reader<200>,
    got: Vec<Got>,
}

impl Line {
    fn new() -> Self {
        Self {
            reader: Reader::new(),
            got: Vec::new(),
        }
    }

    fn send(&mut self, bytes: &[u8]) -> &mut Self {
        for &byte in bytes {
            let got = match self.reader.take(byte) {
                None => continue,
                Some(Input::Text(byte)) => match self.got.last_mut() {
                    Some(Got::Text(text)) => {
                        text.push(byte);
                        continue;
                    }
                    _ => Got::Text(vec![byte]),
                },
                Some(Input::Cut) => Got::Cut,
                Some(Input::Frame(f)) => Got::Frame(f.kind, f.number, f.message.to_vec()),
            };
            self.got.push(got);
        }
        self
    }

    fn quiet(&mut self) -> &mut Self {
        self.reader.quiet();
        self
    }

    fn lost(&mut self) -> &mut Self {
        if let Some(Input::Cut) = self.reader.lost() {
            self.got.push(Got::Cut);
        }
        self
    }
}

fn frame(number: u16, message: &[u8]) -> Vec<u8> {
    let mut buffer = vec![0; room(message.len())];
    encode(&mut buffer, 18, number, |to| to.put(message))
        .unwrap()
        .to_vec()
}

fn text(text: &str) -> Got {
    Got::Text(text.as_bytes().to_vec())
}

/// A request that looks as much like typed text as one can: `help` with Enter around it.
const TYPED: &[u8] = b"\rhelp\r";

#[test]
fn text_and_frames_are_told_apart() {
    let mut line = Line::new();
    line.send(b"he").send(&frame(1, TYPED)).send(b"lp\r");
    line.send(&frame(2, b"")).send(&frame(3, b"\0"));
    line.send(b"\x08\x7f\x03\x0c\x1b[A\t\xc3\xa9");
    let one = |number, message: &[u8]| Got::Frame(18, number, message.to_vec());
    assert_eq!(
        line.got,
        [
            text("he"),
            // Whoever puts the line together must not make `help` of this.
            Got::Cut,
            one(1, TYPED),
            text("lp\r"),
            Got::Cut,
            one(2, b""),
            Got::Cut,
            one(3, b"\0"),
            Got::Text(b"\x08\x7f\x03\x0c\x1b[A\t\xc3\xa9".to_vec()),
        ]
    );
}

/// Every way to spoil a frame: what is left of it, and whether it may still count as whole.
fn spoiled(good: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut all = Vec::new();
    for at in 0..good.len() {
        for bit in 0..8 {
            let mut bytes = good.to_vec();
            bytes[at] ^= 1 << bit;
            all.push((format!("bit {bit} of byte {at}"), bytes));
        }
        let mut missing = good.to_vec();
        missing.remove(at);
        all.push((format!("without byte {at}"), missing));
        let mut double = good.to_vec();
        double.insert(at, good[at]);
        all.push((format!("byte {at} twice"), double));
        all.push((format!("the end is cut at {at}"), good[..at].to_vec()));
        all.push((format!("the start is cut at {at}"), good[at + 1..].to_vec()));
        for more in [&good[..at], &good[at + 1..]] {
            all.push((format!("a part again, {at}"), [good, more].concat()));
        }
    }
    all
}

/// Text before and after it, in every place: the prompt comes back after a second of silence, the next
/// frame counts at once, and nothing of the frame is ever a line.
#[test]
fn a_spoiled_frame_swallows_nothing_and_is_never_a_line() {
    // As the shell sends it: a number, then a line without Enter.
    let good = frame(7, b"\x91\x02\x83\x04restart");
    assert!(!good.contains(&b'\r'));
    let next = Got::Frame(18, 8, b"next".to_vec());
    for (what, bytes) in spoiled(&good) {
        let mut line = Line::new();
        line.send(b"level 4").send(&bytes);
        for got in &line.got {
            if let Got::Text(text) = got {
                assert!(!text.contains(&b'\r'), "{what}: {got:?}");
            }
        }
        let before = line.got.len();
        line.quiet().send(b"help\r");
        let last = line.got.last().unwrap();
        // Behind the last cut, or right behind text if the whole frame is gone.
        assert!(
            matches!(last, Got::Text(text) if text.ends_with(b"help\r")),
            "{what}: {last:?}"
        );
        if bytes.contains(&0) && bytes.last() != Some(&0) {
            assert_eq!(line.got[before..], [text("help\r")], "{what}");
        }

        let mut line = Line::new();
        line.send(&bytes).send(&frame(8, b"next"));
        assert_eq!(line.got.last(), Some(&next), "{what}");
        line.send(b"help\r");
        assert_eq!(line.got.last(), Some(&text("help\r")), "{what}");
    }
}

/// If the driver says that something is missing, not even text with Enter in it comes out of the rest.
#[test]
fn the_rest_behind_lost_input_is_no_text() {
    let good = frame(7, TYPED);
    for from in 0..good.len() {
        let mut line = Line::new();
        line.send(b"level 4").lost().send(&good[from..]);
        let whole = (from == 0).then_some(Got::Frame(18, 7, TYPED.to_vec()));
        let mut expected = vec![text("level 4"), Got::Cut];
        expected.extend(whole.clone());
        assert_eq!(line.got, expected, "{from}");
        // Only silence ends it, or a whole frame.
        line.send(b"0\r");
        if whole.is_some() {
            expected.push(text("0\r"));
        }
        assert_eq!(line.got, expected, "{from}");
        line.quiet().send(b"help\r");
        assert!(matches!(line.got.last(), Some(Got::Text(text)) if text.ends_with(b"help\r")));
    }
}

/// Updates lose nothing by the new reader: whatever comes, it finds the same frames as a receiver alone.
#[test]
fn it_finds_every_frame_that_a_receiver_finds() {
    let mut x = 1u32;
    let mut random = move |below: usize| {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        (x >> 8) as usize % below
    };
    let mut bytes = Vec::new();
    for number in 0..30_000u16 {
        let message: Vec<u8> = (0..random(60)).map(|_| random(256) as u8).collect();
        let mut frame = frame(number, &message);
        match random(8) {
            0 => frame.truncate(random(frame.len())),
            1 => drop(frame.drain(..random(frame.len()))),
            2 => {
                let at = random(frame.len());
                frame[at] ^= 1 << random(8);
            }
            3 => frame.extend(frame.clone()),
            4 => frame.extend((0..random(300)).map(|_| random(256) as u8)),
            5 => frame.extend(b"help\r\n"),
            _ => {}
        }
        bytes.extend(frame);
    }
    let mut receiver = Receiver::<200>::new();
    let mut expected = Vec::new();
    for &byte in &bytes {
        if let Some(f) = receiver.take(byte) {
            expected.push(Got::Frame(f.kind, f.number, f.message.to_vec()));
        }
    }
    let mut line = Line::new();
    // Silence and lost input at any place change nothing about the frames either.
    for (n, part) in bytes.chunks(77).enumerate() {
        match n % 3 {
            0 => line.quiet(),
            1 => line.lost(),
            _ => &mut line,
        }
        .send(part);
    }
    line.got.retain(|got| matches!(got, Got::Frame(..)));
    assert!(expected.len() > 20_000);
    assert!(line.got == expected);
}

/// A part of an update can hold lines of text. If such a frame loses its first zero byte, the version
/// number in its second byte shows that it is no text.
#[test]
fn a_frame_without_its_start_is_no_text() {
    let mut buffer = [0; 100];
    // The number and the kind have no byte that gives the frame away. The checksum may.
    let bytes = encode(&mut buffer, 3, 0x2020, |to| {
        to.put(b"\rrestart\r and so on, up to some length\r")
    })
    .unwrap();
    let mut line = Line::new();
    line.send(&bytes[1..]);
    // Its first byte says how far the next zero is, and looks like a key.
    let lines = line
        .got
        .iter()
        .any(|got| matches!(got, Got::Text(text) if text.len() > 1));
    assert!(!lines, "{:?}", line.got);
}
