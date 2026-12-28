//! The messages, and everything that is none.

use auris_ota_link::{Reason, Receiver, Reply, Request, State, encode};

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
