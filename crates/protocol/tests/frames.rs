//! Messages in pieces, and pieces that are wrong.

use auris_protocol::auris::Reason;
use auris_protocol::{Frames, Joiner, MAX_FRAME, Refusal, limits};

fn refusal(reason: Reason, group: u8, number: u16) -> Result<Option<&'static [u8]>, Refusal> {
    Err(Refusal {
        reason,
        group,
        number,
    })
}

const MALFORMED: Refusal = Refusal {
    reason: Reason::Malformed,
    group: 0,
    number: 0,
};

/// The ATT MTUs of the proposal, and what one write holds then.
#[test]
fn messages_survive_with_every_mtu() {
    let bytes: Vec<u8> = (0..15_550_u32).map(|n| (n * 7 + n / 256) as u8).collect();
    for (mtu, first, next, most) in [
        (23, 17, 19, 1_214),
        (185, 179, 181, 11_582),
        (247, 241, 243, 15_550),
        (512, 241, 243, 15_550),
    ] {
        let room = mtu - 3;
        for length in [4, 5, first, first + 1, first + next, first + next + 1, most] {
            let message = &bytes[..length];
            let mut frames = Frames::new(message, room).unwrap();
            let mut joiner = Joiner::<16_000>::new();
            let mut out = [0; MAX_FRAME];
            let mut count = 0;
            let joined = loop {
                let frame = frames.next(&mut out).unwrap();
                assert!(frame.len() <= room.min(MAX_FRAME));
                count += 1;
                if let Some(message) = joiner.put(frame, 0).unwrap() {
                    break message.to_vec();
                }
            };
            assert_eq!(joined, message);
            assert_eq!(count, 1 + length.saturating_sub(first).div_ceil(next));
            assert_eq!(frames.next(&mut out), None);
        }
        assert!(Frames::new(&bytes[..most], room).is_some());
        let longer = vec![0; most + 1];
        assert!(Frames::new(&longer, room).is_none(), "MTU {mtu}");
    }
    assert!(Frames::new(&bytes[..4], 19).is_none());
    assert!(Frames::new(&[], 20).is_none());
}

#[test]
fn a_wrong_index_is_answered_once() {
    let mut joiner = Joiner::<64>::new();
    // Nothing came before it.
    assert_eq!(joiner.put(&[1, 0], 0), Err(MALFORMED));
    assert_eq!(joiner.put(&[2, 0], 0), Ok(None));
    // One was lost.
    assert_eq!(joiner.put(&[0x80, 9, 0, 1, 2, 3, 4], 0), Ok(None));
    assert_eq!(joiner.put(&[2, 0], 0), Err(MALFORMED));
    assert_eq!(joiner.put(&[3, 0], 0), Ok(None));
    // The next message works.
    assert_eq!(joiner.put(&[0x80, 5, 0, 1, 2, 3, 4], 0), Ok(None));
    assert_eq!(joiner.put(&[1, 5], 0), Ok(Some(&[1, 2, 3, 4, 5][..])));
    // It has ended, so there is no next frame.
    assert_eq!(joiner.put(&[2, 5], 0), Err(MALFORMED));
}

#[test]
fn a_first_frame_drops_the_message_before() {
    let mut joiner = Joiner::<64>::new();
    assert_eq!(joiner.put(&[0x80, 9, 0, 9, 9, 9, 9], 0), Ok(None));
    let got = joiner.put(&[0x80, 4, 0, 1, 2, 3, 4], 0);
    assert_eq!(got, Ok(Some(&[1, 2, 3, 4][..])));
}

#[test]
fn too_long_is_refused_before_anything_is_stored() {
    let mut joiner = Joiner::<64>::new();
    // It names the request, if the frame has its header.
    let got = joiner.put(&[0x80, 65, 0, 0x40, 1, 7, 1], 0);
    assert_eq!(got, refusal(Reason::TooLarge, 0x40, 0x0107));
    assert_eq!(joiner.put(&[1, 0], 0), Ok(None));
    let got = joiner.put(&[0x80, 0xFF, 0xFF, 0x40], 0);
    assert_eq!(got, refusal(Reason::TooLarge, 0, 0));
    let full = [&[0x80, 64, 0][..], &[1; 64]].concat();
    assert_eq!(joiner.put(&full, 0), Ok(Some(&[1; 64][..])));
}

#[test]
fn frames_that_are_none() {
    for frame in [
        &[][..],
        &[0],
        &[0x40, 1],
        &[0x7F, 1],
        &[0x81, 4, 0, 1, 2, 3, 4],
        // Sealed, which is not agreed yet.
        &[0xC0, 4, 0, 1, 2, 3, 4],
        &[0xFF],
        &[0x80],
        &[0x80, 4],
        // Nothing of the message in it.
        &[0x80, 4, 0],
        // Shorter than a header.
        &[0x80, 0, 0],
        &[0x80, 3, 0, 1, 2, 3],
        // More than its length says.
        &[0x80, 4, 0, 1, 2, 3, 4, 5],
    ] {
        let mut joiner = Joiner::<64>::new();
        assert_eq!(joiner.put(frame, 0), Err(MALFORMED), "{frame:02X?}");
    }
    let mut joiner = Joiner::<64>::new();
    assert_eq!(joiner.put(&[0x80, 5, 0, 1, 2, 3, 4], 0), Ok(None));
    assert_eq!(joiner.put(&[1], 0), Err(MALFORMED), "an empty next frame");
}

#[test]
fn the_last_message_stays_until_the_next_frame() {
    let mut joiner = Joiner::<64>::new();
    assert_eq!(joiner.message(), None, "nothing came");
    joiner.put(&[0x80, 5, 0, 1, 2, 3, 4], 0).unwrap();
    assert_eq!(joiner.message(), None, "not whole");
    joiner.put(&[1, 5], 0).unwrap();
    assert_eq!(joiner.message(), Some(&[1, 2, 3, 4, 5][..]));
    joiner.put(&[1, 6], 0).unwrap_err();
    assert_eq!(joiner.message(), None, "broken");
    joiner.put(&[0x80, 4, 0, 1, 2, 3, 4], 0).unwrap();
    assert_eq!(joiner.message(), Some(&[1, 2, 3, 4][..]));
    joiner.put(&[0x80, 65, 0, 1, 2, 3, 4], 0).unwrap_err();
    assert_eq!(joiner.message(), None, "too large");
}

#[test]
fn a_message_that_stops_is_dropped() {
    let first = [0x80, 5, 0, 1, 2, 3, 4];
    // The clock wraps in between.
    let start = u32::MAX - 100;
    let mut joiner = Joiner::<64>::new();
    assert_eq!(joiner.put(&first, start), Ok(None));
    let in_time = start.wrapping_add(limits::FRAME_MS);
    assert!(joiner.put(&[1, 5], in_time).unwrap().is_some());
    assert_eq!(joiner.put(&first, start), Ok(None));
    assert_eq!(joiner.put(&[1, 5], in_time.wrapping_add(1)), Err(MALFORMED));
}
