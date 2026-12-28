//! Messages that go in and come out again.

use auris_log::{
    Buffer, Frame, Loggable, MAX_VALUES, ROOM, Read, Values,
    message::{self, HEAD, MESSAGES, PAYLOAD, STATE, State},
    next_frame, read_values,
};

fn back(values: &[u8]) -> Vec<Read<'_>> {
    read_values(values).map(|v| v.expect("good")).collect()
}

fn one(value: impl Loggable) -> Vec<u8> {
    Values::new(&[value.value()]).as_bytes().to_vec()
}

#[test]
fn numbers_come_back_and_small_ones_are_short() {
    for shift in 0..64 {
        for near in [-1i64, 0, 1] {
            let number = (1u64 << shift).wrapping_add_signed(near);
            let bytes = one(number);
            assert_eq!(back(&bytes), [Read::Unsigned(number)]);
            let needed = 8 - number.leading_zeros() as usize / 8;
            assert_eq!(
                bytes.len(),
                1 + if number == 0 { 0 } else { needed },
                "{number}"
            );
            for number in [number as i64, (number as i64).wrapping_neg()] {
                let bytes = one(number);
                assert_eq!(back(&bytes), [Read::Signed(number)]);
                if (-128..128).contains(&number) {
                    assert_eq!(bytes.len(), 1 + usize::from(number != 0), "{number}");
                }
            }
        }
    }
    assert_eq!(back(&one(i64::MIN)), [Read::Signed(i64::MIN)]);
    assert_eq!(back(&one(-3i8)), [Read::Signed(-3)]);
    assert_eq!(back(&one(usize::MAX)), [Read::Unsigned(usize::MAX as u64)]);
}

#[test]
fn other_values_come_back() {
    assert_eq!(back(&one(true)), [Read::Bool(true)]);
    assert_eq!(back(&one(false)), [Read::Bool(false)]);
    assert_eq!(back(&one(-1.5f32)), [Read::Float(-1.5)]);
    let text = |text, cut| [Read::Text { text, cut }];
    assert_eq!(back(&one("")), text("", false));
    assert_eq!(back(&one("grün")), text("grün", false));
}

/// Nothing is left out without a sign of it, and no character is cut in half.
#[test]
fn only_a_long_text_is_cut_and_says_so() {
    static LONG: &str = "aüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüüü";
    for before in 0..MAX_VALUES {
        for after in 0..MAX_VALUES - before {
            let mut values = vec![u64::MAX.value(); before];
            values.push(LONG.value());
            values.extend(vec![i64::MIN.value(); after]);
            let values = Values::new(&values);
            assert!(values.as_bytes().len() <= ROOM);
            let back = back(values.as_bytes());
            assert_eq!(back.len(), before + 1 + after);
            assert!(
                back[..before]
                    .iter()
                    .all(|v| *v == Read::Unsigned(u64::MAX))
            );
            assert!(
                back[before + 1..]
                    .iter()
                    .all(|v| *v == Read::Signed(i64::MIN))
            );
            let Read::Text { text, cut: true } = back[before] else {
                panic!("{back:?}");
            };
            assert!(text.len() >= 8 && LONG.starts_with(text), "{text}");
        }
    }
    let all = Values::new(&[LONG.value(); MAX_VALUES]);
    assert_eq!(back(all.as_bytes()).len(), MAX_VALUES);
}

/// Whatever arrives, reading it ends, and never panics.
#[test]
fn noise_is_refused() {
    let mut seed = 1u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 24) as u8
    };
    for length in 0..60 {
        for _ in 0..2000 {
            let bytes: Vec<u8> = (0..length).map(|_| noise()).collect();
            let values: Vec<_> = read_values(&bytes).collect();
            assert!(values.len() <= length);
            let wrong = values.iter().position(Result::is_err);
            assert!(wrong.is_none_or(|at| at + 1 == values.len()));
            if let Some(messages) = message::read(&bytes) {
                let used: usize = messages.map(|m| HEAD + m.values.len()).sum();
                assert_eq!(used, length);
            }
        }
    }
    assert!(read_values(&[0x09]).any(|v| v.is_err()));
    assert!(read_values(&[0x04, 1, 2, 3]).any(|v| v.is_err()));
    assert!(read_values(&[0x40, 1, 0xFF]).any(|v| v.is_err()));
}

#[test]
fn a_state_comes_back() {
    let state = State {
        build: *b"\x01\x02\x03\x04\x05\x06\x07\x08",
        next: 0x0102_0304,
        first: true,
    };
    assert_eq!(State::read(&state.to_bytes()), Some(state));
    let mut bytes = state.to_bytes();
    bytes[12] = 2;
    assert_eq!(State::read(&bytes), None);
    assert_eq!(State::read(&bytes[..12]), None);
}

/// The sender, and what arrives on the other side.
struct Line<const N: usize> {
    buffer: Buffer<N>,
    /// The next number, as the other side knows it.
    expected: u32,
    lost: u32,
    /// All that has arrived: the number, the time and the values.
    arrived: Vec<(u32, u64, Vec<u8>)>,
}

impl<const N: usize> Line<N> {
    fn new() -> Self {
        Self {
            buffer: Buffer::new(),
            expected: 0,
            lost: 0,
            arrived: Vec::new(),
        }
    }

    /// Makes the next frame. If `goes_out` is false, the send buffer was full, and then a panic came.
    fn frame(&mut self, old: bool, goes_out: bool) -> Option<Frame> {
        let mut out = [0; PAYLOAD];
        let read = |skip, to: &mut [u8]| self.buffer.read(skip, to);
        let frame = next_frame(&mut out, [7; 8], old, read)?;
        if !goes_out {
            return Some(frame);
        }
        self.buffer.sent(&frame);
        let bytes = &out[..frame.length];
        if frame.kind == STATE {
            let state = State::read(bytes).expect("whole");
            assert_eq!(state.build, [7; 8]);
            let is_first = self.expected == 0 && self.lost == 0 && self.arrived.is_empty();
            assert!(!state.first || is_first);
            assert!(state.next >= self.expected);
            self.lost += state.next - self.expected;
            self.expected = state.next;
        } else {
            for m in message::read(bytes).expect("whole") {
                // Never a gap without a state before it.
                assert_eq!(m.number, self.expected as u16);
                self.arrived
                    .push((self.expected, m.time, m.values.to_vec()));
                self.expected += 1;
            }
        }
        Some(frame)
    }

    fn all(&mut self) {
        while self.frame(false, true).is_some() {}
    }
}

/// Compares a small buffer with a simple list, with messages of all lengths, across its end, and with frames
/// that do not go out.
#[test]
fn every_message_arrives_once_or_is_counted() {
    const SIZE: usize = 256;
    let mut line = Line::<SIZE>::new();
    let mut kept = Vec::new();
    let (mut seed, mut next) = (7u32, 0u32);
    for step in 0..200_000u64 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let roll = seed >> 16;
        if roll % 8 < 7 {
            let values = vec![step as u8; roll as usize % (ROOM + 1)];
            line.buffer.put(next as u16, step, &values);
            kept.push((next, step, values));
            next += 1;
        } else {
            line.frame(roll % 5 == 0, roll % 3 > 0);
        }
    }
    line.all();
    assert_eq!(line.expected, next);
    assert_eq!(line.arrived.len() as u32 + line.lost, next);
    // It went over the end of the short number, and was full often.
    assert!(
        next > 131_072 && line.lost > 1000 && line.arrived.len() > 1000,
        "{next} {} {}",
        line.lost,
        line.arrived.len()
    );
    for (number, time, values) in &line.arrived {
        let (n, t, v) = &kept[*number as usize];
        assert_eq!((number, time, values), (n, t, v));
    }
}

/// The number in a message has 16 bits. A gap can be longer than that.
#[test]
fn a_long_gap_is_counted_where_it_is() {
    for gap in [1, 32_767, 32_768, 40_000, 65_535, 65_536, 70_000, 200_000] {
        let mut line = Line::<256>::new();
        line.buffer.put(0, 0, &[]);
        line.all();
        // It fits exactly, so all behind it are dropped.
        for _ in 0..4 {
            line.buffer.put(0, 0, &[1; 53]);
        }
        for _ in 0..gap {
            line.buffer.put(0, 0, &[]);
        }
        for _ in 0..4 {
            assert_eq!(line.frame(false, true).expect("it waits").kind, MESSAGES);
        }
        // Behind the gap, before it was sent.
        line.buffer.put(0, 9, &[]);
        line.buffer.put(0, 9, &[]);
        assert_eq!(line.frame(false, true).expect("the gap").kind, STATE);
        assert_eq!(line.lost, gap);
        line.all();
        let numbers: Vec<_> = line.arrived.iter().map(|(n, ..)| *n).collect();
        assert_eq!(numbers, [0, 1, 2, 3, 4, gap + 5, gap + 6]);
        assert_eq!((line.lost, line.expected), (gap, gap + 7));
    }
}

/// The send buffer was full, so the frame was only made. Whoever sends the rest finds everything.
#[test]
fn a_frame_that_did_not_go_out_loses_nothing() {
    let mut line = Line::<1024>::new();
    for n in 0..12 {
        line.buffer.put(n, 0, &[0]);
    }
    // Also the first state of all, which says that this is a new start.
    let first = line.frame(true, false).expect("a state");
    assert_eq!((first.kind, first.removes()), (STATE, 0));
    line.frame(true, true);
    assert_eq!(line.frame(false, false).expect("messages").kind, MESSAGES);
    line.all();
    assert_eq!((line.arrived.len(), line.lost), (12, 0));
    assert!(line.frame(false, true).is_none());
}

#[test]
fn it_says_something_only_if_there_is_something() {
    let mut line = Line::<256>::new();
    assert_eq!(line.frame(false, true).expect("the start").kind, STATE);
    assert!(line.frame(true, true).is_none());
    line.buffer.put(0, 0, &[]);
    assert_eq!(line.frame(true, true).expect("an old state").kind, STATE);
    assert_eq!(line.frame(false, true).expect("it waits").kind, MESSAGES);
    assert!(line.frame(true, true).is_none());
}

#[test]
fn a_message_that_does_not_fit_the_frame_stays() {
    let mut buffer = Buffer::<256>::new();
    buffer.put(1, 5, &[0; 20]);
    assert_eq!(buffer.read(0, &mut [0; 30]).length, 0);
    assert_eq!(buffer.read(0, &mut [0; 31]).length, 31);
    assert_eq!(buffer.read(31, &mut [0; 31]).length, 0);
}
