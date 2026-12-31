//! Frames, and everything that is none.

use auris_link::{Receiver, encode, room};

fn frame(number: u16, message: &[u8]) -> Vec<u8> {
    let mut buffer = vec![0xEE; room(message.len())];
    encode(&mut buffer, 7, number, |to| to.put(message))
        .unwrap()
        .to_vec()
}

/// The numbers and messages of all frames in these bytes.
fn read<const N: usize>(receiver: &mut Receiver<N>, bytes: &[u8]) -> Vec<(u16, Vec<u8>)> {
    let mut found = Vec::new();
    for &byte in bytes {
        if let Some(frame) = receiver.take(byte) {
            assert_eq!(frame.kind, 7);
            found.push((frame.number, frame.message.to_vec()));
        }
    }
    found
}

fn noise(seed: u32) -> impl Iterator<Item = u8> {
    let mut x = seed;
    std::iter::repeat_with(move || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        (x >> 8) as u8
    })
}

/// Zeros, no zeros, noise and a pattern.
fn some_message(kind: u8, length: usize) -> Vec<u8> {
    match kind {
        0 => vec![0; length],
        1 => vec![0xFF; length],
        2 => noise(length as u32 + 1).take(length).collect(),
        _ => (0..length).map(|i| (i % 254) as u8).collect(),
    }
}

/// COBS has special cases around 254 bytes, with and without zeros.
#[test]
fn every_length_comes_back() {
    for length in 0..1100 {
        for kind in 0..4 {
            let message = some_message(kind, length);
            let bytes = frame(length as u16, &message);
            assert!(bytes.len() <= room(length));
            let (ends, inside) = (
                [bytes[0], bytes[bytes.len() - 1]],
                &bytes[1..bytes.len() - 1],
            );
            assert!(ends == [0, 0] && !inside.contains(&0));
            let mut receiver = Receiver::<1200>::new();
            assert_eq!(read(&mut receiver, &bytes), [(length as u16, message)]);
        }
    }
}

#[test]
fn a_message_that_is_too_long_is_not_sent() {
    for length in 0..300 {
        let mut buffer = vec![0; room(length) + 1];
        assert!(encode(&mut buffer, 1, 1, |to| to.put(&vec![1; length + 3])).is_err());
    }
    assert!(encode(&mut [], 1, 1, |_| ()).is_err());
}

#[test]
fn text_around_frames_does_no_harm() {
    let mut line = b"hello, running for 1 s\n".to_vec();
    line.extend(frame(1, b"one"));
    line.extend("h\u{e9}llo\r\n".bytes());
    line.extend(frame(2, b"two"));
    line.extend(frame(3, b"three"));
    line.extend(b"bye");
    let mut receiver = Receiver::<64>::new();
    let found = read(&mut receiver, &line);
    let expected = [(1, &b"one"[..]), (2, b"two"), (3, b"three")];
    assert_eq!(found, expected.map(|(n, text)| (n, text.to_vec())));
}

#[test]
fn another_version_of_the_format_is_ignored() {
    // Version, kind, number and message, without a zero.
    for (version, frames) in [(1, 1), (2, 0)] {
        let mut content = vec![version, 7, 1, 1, b'x'];
        content.extend(auris_boot::crc32(&content).to_le_bytes());
        assert!(!content.contains(&0));
        let bytes = [&[0, content.len() as u8 + 1][..], &content, &[0]].concat();
        assert_eq!(read(&mut Receiver::<64>::new(), &bytes).len(), frames);
    }
}

/// Longer than the buffer, with and without a zero in it. The next frame counts again.
#[test]
fn too_much_is_dropped() {
    let mut receiver = Receiver::<64>::new();
    assert_eq!(read(&mut receiver, &[b'x'; 10_000]), []);
    assert_eq!(read(&mut receiver, &frame(1, &[5; 100])), []);
    assert_eq!(read(&mut receiver, &frame(2, b"ok")).len(), 1);
}

#[test]
fn a_damaged_or_cut_frame_is_dropped_and_the_next_one_is_not() {
    let good = frame(9, b"some \0 message");
    let after = frame(10, b"next");
    for at in 0..good.len() {
        for bit in 0..8 {
            let mut bytes = good.clone();
            bytes[at] ^= 1 << bit;
            bytes.extend(&after);
            let found = read(&mut Receiver::<64>::new(), &bytes);
            assert_eq!(found.last().unwrap().0, 10, "bit {bit} of {at}");
            // A zero that is damaged at the start or the end leaves the frame itself whole.
            let inside = (1..good.len() - 1).contains(&at);
            assert!(!inside || found.len() == 1, "bit {bit} of {at}");
        }
        for bytes in [&good[..at], &good[at + 1..]] {
            let mut bytes = bytes.to_vec();
            bytes.extend(&after);
            let found = read(&mut Receiver::<64>::new(), &bytes);
            assert_eq!(found.last().unwrap().0, 10, "cut at {at}");
        }
        let mut missing = good.clone();
        missing.remove(at);
        missing.extend(&after);
        let found = read(&mut Receiver::<64>::new(), &missing);
        assert_eq!(found.last().unwrap().0, 10, "without {at}");
    }
}

/// Ten million bytes, a third of them zeros, so that many short frames end.
#[test]
fn noise_is_never_a_frame() {
    let mut receiver = Receiver::<1100>::new();
    for (byte, zero) in noise(1).zip(noise(77)).take(10_000_000) {
        assert!(receiver.take(if zero < 85 { 0 } else { byte }).is_none());
    }
}

/// Each `auris` has to understand each program, so no byte of a frame may ever change. The numbers here
/// were taken before this package existed.
#[test]
fn the_bytes_of_a_frame_never_change() {
    let mut buffer = [0; 40];
    let empty = encode(&mut buffer, 1, 7, |_| ()).unwrap();
    assert_eq!(empty, [0, 4, 1, 1, 7, 5, 137, 68, 123, 215, 0]);
    let zeros = encode(&mut buffer, 4, 0x0102, |to| to.put(&[9, 0, 0, 8])).unwrap();
    assert_eq!(zeros, [0, 6, 1, 4, 2, 1, 9, 1, 6, 8, 231, 180, 188, 94, 0]);
    let mut all = Vec::new();
    for length in 0..1100 {
        for kind in 0..4 {
            let message = some_message(kind, length);
            let mut buffer = vec![0xEE; room(length)];
            let bytes = encode(&mut buffer, kind, length as u16, |to| to.put(&message));
            all.extend(bytes.unwrap());
        }
    }
    assert_eq!(
        (all.len(), auris_boot::crc32(&all)),
        (2_469_165, 0x1FB3_EC93)
    );
}
