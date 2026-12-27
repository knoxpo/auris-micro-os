//! Frames, and everything that is none.

use auris_ota_link::{Reason, Receiver, Reply, Request, State, encode, room};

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

/// COBS has special cases around 254 bytes, with and without zeros.
#[test]
fn every_length_comes_back() {
    for length in 0..1100 {
        for kind in 0..4 {
            let message: Vec<u8> = match kind {
                0 => vec![0; length],
                1 => vec![0xFF; length],
                2 => noise(length as u32 + 1).take(length).collect(),
                _ => (0..length).map(|i| (i % 254) as u8).collect(),
            };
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

#[test]
fn every_refusal_has_its_own_reason() {
    use auris_ota::{Error, NotReady, Refusal};
    type Any = Error<()>;
    let refused = |refusal| Reason::from(Any::Refused(refusal));
    let not_ready = |why| refused(Refusal::NotReady(why));
    let reasons = [
        refused(Refusal::NoUpdates),
        refused(Refusal::Manifest),
        refused(Refusal::Signature),
        refused(Refusal::Product),
        refused(Refusal::BoardRevision),
        refused(Refusal::Target),
        refused(Refusal::Size),
        refused(Refusal::SameVersion),
        refused(Refusal::OlderVersion),
        refused(Refusal::OlderEpoch),
        refused(Refusal::Bootloader),
        refused(Refusal::FlashLayout),
        not_ready(NotReady::Busy),
        not_ready(NotReady::Power),
        not_ready(NotReady::OutputActive),
        Any::Boot(auris_boot::Error::NotConfirmed).into(),
        Any::Boot(auris_boot::Error::Flash(())).into(),
        Any::Length.into(),
        Any::WrongImage.into(),
        Reason::NoOffer,
    ];
    // In the order of the table in the docs.
    for (i, reason) in reasons.into_iter().enumerate() {
        assert_eq!(reason as usize, i + 1, "{reason:?}");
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

#[test]
fn messages_come_back() {
    let signature = [3; 64];
    let mut buffer = [0; 5000];
    let part = [9; 4096];
    for request in [
        Request::Hello,
        Request::Offer {
            signature: &signature,
            manifest: b"manifest",
        },
        Request::Part {
            release: 1,
            offset: 0x0102_0304,
            data: &part,
        },
        Request::Finish { release: u32::MAX },
    ] {
        let bytes = encode(&mut buffer, request.kind(), 5, |to| request.write(to)).unwrap();
        let mut receiver = Receiver::<5000>::new();
        let (last, start) = bytes.split_last().unwrap();
        assert!(start.iter().all(|&b| receiver.take(b).is_none()));
        let frame = receiver.take(*last).unwrap();
        assert_eq!(Request::read(&frame), Some(request));
        assert_eq!(Reply::read(&frame), None);
    }
    let reply = Reply::Status {
        version: [1, 2, 65535],
        state: State::OnTrial,
        product: "lamp",
    };
    let bytes = encode(&mut buffer, reply.kind(), 5, |to| reply.write(to)).unwrap();
    // As the tables in the source and in the docs say it.
    assert_eq!(bytes[..8], [0, 4, 1, 129, 5, 2, 1, 2]);
}

/// Every other length of a message is refused, and so are unknown kinds.
#[test]
fn only_whole_messages_count() {
    let good = |kind: u8, length: usize| match kind {
        1 => length == 0,
        2 => (64..=64 + 256).contains(&length),
        3 => (9..=8 + 4096).contains(&length),
        4 | 131 => length == 4,
        129 => (7..=39).contains(&length),
        130 => length == 10,
        132 => length == 1,
        _ => false,
    };
    let mut buffer = [0; 4500];
    let mut receiver = Receiver::<4500>::new();
    for kind in 0..=255 {
        for length in (0..400).chain([4103, 4104, 4105]) {
            // For a state and a reason, 1 is a known number. A product is text.
            let bytes = encode(&mut buffer, kind, 0, |to| {
                for i in 0..length {
                    to.put(&[if kind == 129 && i > 6 { b'a' } else { 1 }]);
                }
            })
            .unwrap();
            let mut read = false;
            for &byte in bytes {
                if let Some(frame) = receiver.take(byte) {
                    read = Request::read(&frame).is_some() || Reply::read(&frame).is_some();
                }
            }
            assert_eq!(read, good(kind, length), "kind {kind}, {length} bytes");
        }
    }
}
