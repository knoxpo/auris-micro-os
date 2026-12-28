//! The calculation against published values and a second version in Python, then the rules of a connection.

use aes::{Aes128, cipher::KeyInit};

use crate::Characteristic::{Reply, Request, Telemetry};
use crate::*;

const PROPOSAL: &str = include_str!("../../../proposals/connect-sealing.md");
const APP_KEY: [u8; 16] = [0xA5; 16];
const DEVICE_KEY: [u8; 16] = [0xD6; 16];

fn unhex(text: &str) -> Vec<u8> {
    let digits: Vec<_> = text.chars().filter_map(|c| c.to_digit(16)).collect();
    digits.chunks(2).map(|d| (d[0] << 4 | d[1]) as u8).collect()
}

struct Case {
    source: &'static str,
    key: [u8; 16],
    nonce: [u8; 13],
    extra: Vec<u8>,
    text: Vec<u8>,
    sealed: Vec<u8>,
    right: bool,
}

fn cases() -> Vec<Case> {
    let files = [
        include_str!("../cases/published.txt"),
        include_str!("../cases/random.txt"),
    ];
    let lines = files.into_iter().flat_map(str::lines);
    let lines = lines.filter(|line| !line.starts_with('#'));
    let cases = lines.map(|line| {
        let part: Vec<_> = line.split(' ').collect();
        assert_eq!(part.len(), 7);
        let hex = |i: usize| match part[i] {
            "-" => vec![],
            hex => unhex(hex),
        };
        Case {
            source: part[0],
            key: hex(1).try_into().unwrap(),
            nonce: hex(2).try_into().unwrap(),
            extra: hex(3),
            text: hex(4),
            sealed: hex(5),
            right: part[6] == "1",
        }
    });
    cases.collect()
}

fn is_clear(bytes: &[u8]) -> bool {
    bytes.iter().all(|byte| *byte == 0)
}

/// The text, if `sealed` opens. If not, the buffer has to be clear.
fn open_all<const T: usize>(
    key: &[u8; 16],
    nonce: &[u8; 13],
    extra: &[u8],
    sealed: &[u8],
) -> Option<Vec<u8>> {
    let (text, tag) = sealed.split_last_chunk::<T>().unwrap();
    let mut text = text.to_vec();
    let right = ccm::open(&Aes128::new(key.into()), nonce, extra, &mut text, tag);
    assert!(right || is_clear(&text));
    right.then_some(text)
}

fn check<const T: usize>(case: &Case) {
    let Case {
        key, nonce, extra, ..
    } = case;
    let opened = open_all::<T>(key, nonce, extra, &case.sealed);
    if !case.right {
        assert_eq!(opened, None);
        return;
    }
    assert_eq!(opened.as_ref(), Some(&case.text));
    let mut sealed = case.text.clone();
    let tag = ccm::seal::<T>(&Aes128::new(key.into()), nonce, extra, &mut sealed);
    sealed.extend(tag.unwrap());
    assert_eq!(sealed, case.sealed);
}

#[test]
fn published_values_and_random_cases() {
    let mut count = [0; 4];
    for case in cases() {
        match (case.source, case.sealed.len() - case.text.len()) {
            ("rfc3610", 8) => check::<8>(&case),
            ("rfc3610", 10) => check::<10>(&case),
            (_, 16) => check::<16>(&case),
            other => panic!("{other:?}"),
        }
        count[match (case.source, case.right) {
            ("rfc3610", _) => 0,
            ("nist", true) => 1,
            ("nist", false) => 2,
            _ => 3,
        }] += 1;
    }
    assert_eq!(count, [24, 620, 40, 271]);
}

/// Example 4 of SP 800-38C has the right key and nonce, but 65,536 extra bytes, which this version does not
/// take. They only change the tag, so the rest has to be equal.
#[test]
fn the_text_of_sp_800_38c() {
    let key = core::array::from_fn(|i| 0x40 + i as u8);
    let nonce = core::array::from_fn(|i| 0x10 + i as u8);
    let mut text: Vec<u8> = (0x20..0x40).collect();
    ccm::seal::<14>(&Aes128::new(&key.into()), &nonce, &[], &mut text).unwrap();
    let published = "69915dad1e84c6376a68c2967e4dab615ae0fd1faec44cc484828529463ccf72";
    assert_eq!(text, unhex(published));
}

#[test]
fn every_changed_bit_of_the_calculation_is_refused() {
    let random = cases().into_iter().filter(|case| case.source == "random");
    // The few long ones take most of the time, and add no other blocks.
    for case in random.filter(|case| case.sealed.len() < 150) {
        let mut parts = [
            case.key.to_vec(),
            case.nonce.to_vec(),
            case.extra,
            case.sealed,
        ];
        for part in 0..parts.len() {
            for bit in 0..parts[part].len() * 8 {
                parts[part][bit / 8] ^= 1 << (bit % 8);
                let [key, nonce, extra, sealed] = &parts;
                let key = key[..].try_into().unwrap();
                let nonce = nonce[..].try_into().unwrap();
                assert_eq!(open_all::<16>(key, nonce, extra, sealed), None);
                parts[part][bit / 8] ^= 1 << (bit % 8);
            }
        }
    }
}

#[test]
fn the_limits_of_the_calculation() {
    let aes = Aes128::new(&APP_KEY.into());
    let nonce = [9; 13];
    for (length, fits) in [(65_535, true), (65_536, false)] {
        let mut text = vec![0x55; length];
        let tag = ccm::seal::<16>(&aes, &nonce, &[], &mut text);
        assert_eq!(tag.is_some(), fits);
        assert_eq!(text.iter().all(|byte| *byte == 0x55), !fits);
        assert!(!ccm::open(&aes, &nonce, &[], &mut text, &[0; 16]));
        assert!(is_clear(&text));
    }
    for (length, fits) in [(65_279, true), (65_280, false)] {
        let tag = ccm::seal::<16>(&aes, &nonce, &vec![3; length], &mut [1; 40]);
        assert_eq!(tag.is_some(), fits);
    }
}

fn start(side: Side, mut from_app: [u8; 16], mut from_device: [u8; 16]) -> Sealing {
    let mut sealing = Sealing::new();
    let keys = Keys {
        from_app: &mut from_app,
        from_device: &mut from_device,
    };
    assert_eq!(sealing.start(side, keys), Ok(()));
    assert!(is_clear(&from_app) && is_clear(&from_device));
    sealing
}

/// The device and the app of one connection.
fn both() -> (Sealing, Sealing) {
    (
        start(Side::Device, APP_KEY, DEVICE_KEY),
        start(Side::App, APP_KEY, DEVICE_KEY),
    )
}

fn seal(from: &mut Sealing, on: Characteristic, message: &[u8]) -> Vec<u8> {
    let mut out = [0; SEALED_MAX];
    from.seal(on, message, &mut out).unwrap().to_vec()
}

fn opens(by: &mut Sealing, on: Characteristic, sealed: &[u8], message: &[u8]) {
    assert_eq!(by.open(on, &mut sealed.to_vec()), Ok(message));
}

/// This message ends the connection and leaves nothing in the buffer. After it, not even `next` opens, which
/// is the message that was right, and nothing is sealed.
fn ends(by: &mut Sealing, on: Characteristic, wrong: &[u8], next: (Characteristic, &[u8])) {
    for (on, sealed) in [(on, wrong), next] {
        let mut buffer = sealed.to_vec();
        assert_eq!(by.open(on, &mut buffer), Err(Ended));
        assert!(is_clear(&buffer));
        assert!(by.is_ended());
    }
    does_nothing(by);
}

#[test]
fn the_examples_of_the_proposal() {
    let blocks = PROPOSAL.split("```hex ").skip(1);
    let examples: std::collections::BTreeMap<_, _> = blocks
        .map(|block| {
            let (name, rest) = block.split_once('\n').unwrap();
            (name, unhex(rest.split_once("```").unwrap().0))
        })
        .collect();
    let key = |name| <[u8; 16]>::try_from(&examples[name][..]).unwrap();
    let mut device = start(Side::Device, key("from-app"), key("from-device"));
    let mut app = start(Side::App, key("from-app"), key("from-device"));
    let mut used = 2;
    for (name, on, room) in [
        ("request", Request, 20),
        ("reply", Reply, 244),
        ("telemetry", Telemetry, 244),
        ("second-reply", Reply, 244),
    ] {
        let example = |part: &str| &examples[&*format!("{name}-{part}")];
        let (from, to) = match on {
            Request => (&mut app, &mut device),
            _ => (&mut device, &mut app),
        };
        assert_eq!(from.sends.nonce(on).unwrap(), example("nonce")[..]);
        let sealed = seal(from, on, example("text"));
        assert_eq!(&sealed, example("sealed"));
        opens(to, on, &sealed, example("text"));

        // The frames are the work of `crates/protocol`, which does not know C0 yet.
        let (first, rest) = sealed.split_at(sealed.len().min(room - 3));
        let mut frames = vec![[&[0xC0, sealed.len() as u8, 0], first].concat()];
        for part in rest.chunks(room - 1) {
            frames.push([&[frames.len() as u8], part].concat());
        }
        for (i, frame) in frames.iter().enumerate() {
            assert_eq!(frame, example(&format!("frame-{}", i + 1)));
        }
        used += 3 + frames.len();
    }
    assert_eq!(used, examples.len());
}

/// The ESP32 compares the same message in `seal-test`.
#[test]
fn the_longest_message_as_made_with_python() {
    let key = core::array::from_fn(|i| 0xD0 + i as u8);
    let text: [u8; MESSAGE_MAX] = core::array::from_fn(|i| (i * 7) as u8);
    let sealed = seal(&mut start(Side::Device, APP_KEY, key), Reply, &text);
    assert_eq!(sealed, unhex(include_str!("../cases/long.txt")));
}

#[test]
fn every_length_goes_both_ways() {
    let (mut device, mut app) = both();
    let text: [u8; MESSAGE_MAX] = core::array::from_fn(|i| (i * 7) as u8);
    for length in 1..=MESSAGE_MAX {
        let text = &text[..length];
        for on in [Request, Reply, Telemetry] {
            let (from, to) = match on {
                Request => (&mut app, &mut device),
                _ => (&mut device, &mut app),
            };
            let sealed = seal(from, on, text);
            assert_eq!(sealed.len(), length + ADDED);
            assert_eq!(sealed[..4], (length as u32).to_le_bytes());
            opens(to, on, &sealed, text);
        }
    }
}

#[test]
fn each_characteristic_has_its_own_counter() {
    let (mut device, mut app) = both();
    let telemetry = [b"one", b"two"].map(|text| seal(&mut device, Telemetry, text));
    let reply = seal(&mut device, Reply, b"one");
    // The same text and counter, but another nonce.
    assert_eq!(reply[..4], telemetry[0][..4]);
    assert_ne!(reply[4..7], telemetry[0][4..7]);
    // Bluetooth keeps the order only inside a characteristic.
    opens(&mut app, Telemetry, &telemetry[0], b"one");
    opens(&mut app, Reply, &reply, b"one");
    opens(&mut app, Telemetry, &telemetry[1], b"two");
}

#[test]
fn every_changed_bit_ends_the_connection() {
    for text in [
        &b"x"[..],
        b"a message of more than one block, so it has three",
    ] {
        let sealed = seal(&mut both().1, Request, text);
        for bit in 0..sealed.len() * 8 {
            let mut wrong = sealed.clone();
            wrong[bit / 8] ^= 1 << (bit % 8);
            ends(&mut both().0, Request, &wrong, (Request, &sealed));
        }
    }
}

#[test]
fn every_other_length_ends_the_connection() {
    let sealed = seal(&mut both().1, Request, &[7; 40]);
    for length in 0..sealed.len() {
        ends(
            &mut both().0,
            Request,
            &sealed[..length],
            (Request, &sealed),
        );
        ends(
            &mut both().0,
            Request,
            &sealed[sealed.len() - length..],
            (Request, &sealed),
        );
    }
    for more in 1..=600 {
        let longer = [&sealed[..], &vec![0; more]].concat();
        ends(&mut both().0, Request, &longer, (Request, &sealed));
    }
}

/// With a right tag, so that only the rule about the length can refuse them.
#[test]
fn an_empty_or_too_long_message_ends_the_connection() {
    let next = seal(&mut both().1, Request, b"next");
    for length in [0, MESSAGE_MAX + 1] {
        let mut app = both().1;
        let mut sealed = vec![0; length + ADDED];
        sealed[COUNTER..][..length].fill(1);
        app.sends.seal(Request, &mut sealed).unwrap();
        ends(&mut both().0, Request, &sealed, (Request, &next));
    }
}

#[test]
fn only_the_next_message_opens() {
    let (_, mut app) = both();
    let sealed = [b"0", b"1", b"2", b"3"].map(|text| seal(&mut app, Request, text));
    for wrong in [0, 1, 3] {
        // The device has opened two. 1 comes again, 0 is older, and before 3 one is missing.
        let mut device = both().0;
        opens(&mut device, Request, &sealed[0], b"0");
        opens(&mut device, Request, &sealed[1], b"1");
        ends(&mut device, Request, &sealed[wrong], (Request, &sealed[2]));
    }
    // Two are swapped.
    ends(&mut both().0, Request, &sealed[1], (Request, &sealed[0]));
    // The right counter, but the text and the tag of another message.
    let mixed = [&sealed[0][..4], &sealed[1][4..]].concat();
    ends(&mut both().0, Request, &mixed, (Request, &sealed[0]));
}

#[test]
fn a_message_in_another_characteristic_ends_the_connection() {
    let (mut device, mut app) = both();
    let reply = seal(&mut device, Reply, b"reply");
    let telemetry = seal(&mut device, Telemetry, b"telemetry");
    let request = seal(&mut app, Request, b"request");
    ends(&mut both().1, Telemetry, &reply, (Reply, &reply));
    ends(&mut both().1, Reply, &telemetry, (Telemetry, &telemetry));
    // Where only the other side sends, nothing opens, not even with a right tag.
    ends(&mut both().1, Request, &reply, (Reply, &reply));
    ends(&mut both().0, Reply, &request, (Request, &request));
    let mut foreign = [0; 5 + ADDED];
    foreign[COUNTER..][..5].copy_from_slice(b"reply");
    let mut other = both().1;
    other.sends.from = Side::Device;
    other.sends.seal(Reply, &mut foreign).unwrap();
    ends(&mut both().0, Reply, &foreign, (Request, &request));
}

#[test]
fn a_message_of_the_other_direction_ends_the_connection() {
    let (mut device, mut app) = both();
    let reply = seal(&mut device, Reply, b"text");
    let request = seal(&mut app, Request, b"text");
    ends(&mut both().0, Request, &reply, (Request, &request));
    ends(&mut both().1, Reply, &request, (Reply, &reply));
    // The same nonce, but the key of the other direction.
    let mut swapped = start(Side::App, DEVICE_KEY, APP_KEY);
    let wrong = seal(&mut swapped, Request, b"text");
    ends(&mut both().0, Request, &wrong, (Request, &request));
}

#[test]
fn a_message_of_an_earlier_connection_ends_the_connection() {
    let old = seal(&mut both().1, Request, b"text");
    let keys = || ([1; 16], [2; 16]);
    let (from_app, from_device) = keys();
    let new = seal(
        &mut start(Side::App, from_app, from_device),
        Request,
        b"text",
    );
    let mut device = start(Side::Device, from_app, from_device);
    ends(&mut device, Request, &old, (Request, &new));
}

#[test]
fn a_counter_never_starts_again() {
    let (mut device, mut app) = both();
    app.sends.next[0] = u32::MAX;
    device.receives.next[0] = u32::MAX;
    let last = seal(&mut app, Request, b"last");
    assert_eq!(last[..4], [0xFF; 4]);
    opens(&mut device, Request, &last, b"last");

    let mut out = [0; SEALED_MAX];
    let next = app.seal(Request, b"next", &mut out);
    assert_eq!(next, Err(NotSealed::Ended));
    assert!(is_clear(&out) && app.is_ended());

    // Neither counter 0 nor 1 follows on the last one, also with a right tag.
    for counter in [0u32, 1] {
        let (mut device, _) = both();
        device.receives.next[0] = 0;
        let mut nonce = [0; 13];
        nonce[0] = Request as u8;
        nonce[9..].copy_from_slice(&counter.to_le_bytes());
        let mut text = *b"next";
        let tag = ccm::seal::<16>(&Aes128::new(&APP_KEY.into()), &nonce, &[], &mut text);
        let wrong = [&nonce[9..], &text, &tag.unwrap()].concat();
        ends(&mut device, Request, &wrong, (Request, &last));
    }
}

/// When one characteristic has used up its counters, the whole direction is over.
#[test]
fn the_end_of_one_counter_ends_the_others() {
    let mut device = both().0;
    device.sends.next[2] = 0;
    seal(&mut device, Reply, b"fine");
    let mut out = [0; SEALED_MAX];
    let end = device.seal(Telemetry, b"text", &mut out);
    assert_eq!(end, Err(NotSealed::Ended));
    // Also what the other side sends.
    does_nothing(&mut device);
}

/// Each direction has its own key, but a fault in one is the end of both.
#[test]
fn a_wrong_message_also_ends_what_this_side_sends() {
    let (mut device, mut app) = both();
    seal(&mut device, Reply, b"fine");
    let mut wrong = seal(&mut app, Request, b"text");
    wrong[5] ^= 1;
    assert_eq!(device.open(Request, &mut wrong), Err(Ended));
    let mut out = [0; SEALED_MAX];
    for on in [Reply, Telemetry] {
        assert_eq!(device.seal(on, b"text", &mut out), Err(NotSealed::Ended));
    }
    assert!(is_clear(&out) && device.sends.aes.is_none());
}

#[test]
fn a_mistake_of_the_program_uses_up_nothing() {
    let (mut device, mut app) = both();
    let mut out = [0; SEALED_MAX];
    for (on, length) in [
        (Request, 0),
        (Request, MESSAGE_MAX + 1),
        (Reply, 5),
        (Telemetry, 5),
    ] {
        let refused = app.seal(on, &vec![1; length], &mut out);
        assert_eq!(refused, Err(NotSealed::Message));
    }
    let refused = device.seal(Request, b"text", &mut out);
    assert_eq!(refused, Err(NotSealed::Message));
    assert!(is_clear(&out));
    let sealed = seal(&mut app, Request, b"text");
    opens(&mut device, Request, &sealed, b"text");
}

#[test]
fn a_message_in_its_place_gives_the_same() {
    for length in [1, 15, 16, 17, MESSAGE_MAX] {
        let text = vec![7; length];
        let expected = seal(&mut both().0, Reply, &text);
        // What is around it does not count.
        let mut out = vec![0xAB; length + ADDED];
        out[COUNTER..][..length].copy_from_slice(&text);
        let mut device = both().0;
        assert_eq!(device.seal_in_place(Reply, &mut out), Ok(&expected[..]));
        opens(&mut both().1, Reply, &out, &text);
    }
    let mut device = both().0;
    for length in [0, ADDED, SEALED_MAX + 1] {
        let mut out = vec![1; length];
        let refused = device.seal_in_place(Reply, &mut out);
        assert_eq!(refused, Err(NotSealed::Message));
    }
    let mut out = [1; 30];
    let refused = device.seal_in_place(Request, &mut out);
    assert_eq!(refused, Err(NotSealed::Message));
    device.end();
    let refused = device.seal_in_place(Reply, &mut out);
    assert_eq!(refused, Err(NotSealed::Ended));
}

fn does_nothing(sealing: &mut Sealing) {
    assert!(sealing.is_ended());
    assert!(sealing.sends.aes.is_none() && sealing.receives.aes.is_none());
    let mut out = [0; SEALED_MAX];
    for on in [Request, Reply, Telemetry] {
        let sealed = sealing.seal(on, b"text", &mut out);
        assert_eq!(sealed, Err(NotSealed::Ended));
        assert_eq!(sealing.open(on, &mut [1; 30]), Err(Ended));
    }
    assert!(is_clear(&out));
}

#[test]
fn without_keys_it_does_nothing() {
    does_nothing(&mut Sealing::new());
    does_nothing(&mut Sealing::default());
    let mut device = both().0;
    device.end();
    does_nothing(&mut device);
}

#[test]
fn bad_keys_do_not_start() {
    let one_byte = |i: usize| {
        let mut key = [0; 16];
        key[i] = 1;
        key
    };
    for (mut from_app, mut from_device) in [
        ([0; 16], DEVICE_KEY),
        (APP_KEY, [0; 16]),
        ([0; 16], [0; 16]),
        (APP_KEY, APP_KEY),
    ] {
        // Also what was there before ends.
        let mut device = both().0;
        let keys = Keys {
            from_app: &mut from_app,
            from_device: &mut from_device,
        };
        assert_eq!(device.start(Side::Device, keys), Err(BadKeys));
        assert!(is_clear(&from_app) && is_clear(&from_device));
        does_nothing(&mut device);
    }
    // One bit is enough to be another key.
    start(Side::App, one_byte(0), one_byte(15));
}

/// The keys are cleared by the first start, so the same variables cannot start again.
#[test]
fn the_same_keys_start_only_once() {
    let (mut from_app, mut from_device) = (APP_KEY, DEVICE_KEY);
    let mut device = Sealing::new();
    for result in [Ok(()), Err(BadKeys)] {
        let keys = Keys {
            from_app: &mut from_app,
            from_device: &mut from_device,
        };
        assert_eq!(device.start(Side::Device, keys), result);
    }
    does_nothing(&mut device);
}

#[test]
fn a_new_connection_starts_at_one_with_new_keys() {
    let (mut device, mut app) = both();
    let old = seal(&mut app, Request, b"text");
    opens(&mut device, Request, &old, b"text");
    for (sealing, side) in [(&mut device, Side::Device), (&mut app, Side::App)] {
        let keys = Keys {
            from_app: &mut [1; 16],
            from_device: &mut [2; 16],
        };
        sealing.start(side, keys).unwrap();
    }
    let new = seal(&mut app, Request, b"text");
    assert_eq!(new[..4], old[..4]);
    assert_ne!(new[4..], old[4..]);
    opens(&mut device, Request, &new, b"text");
}
