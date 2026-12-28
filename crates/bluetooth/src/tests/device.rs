//! What a device does about phones that pair and encrypt. With the real host above it, it is tested in
//! `crates/auris/tests/stored_keys.rs`.

use bt_hci::cmd::le::LeLongTermKeyRequestReply;

use super::*;

/// Asks to pair, and wants to tell its address later.
const PAIR: [u8; 7] = [1, 3, 0, 9, 16, 3, 3];
const DONE: [u8; 7] = [4, 0x08, 4, 0, 1, 0, 1];

fn phone() -> ConnHandle {
    ConnHandle::new(1)
}

fn message(connection: u8, message: &[u8]) -> Vec<u8> {
    let length = message.len() as u8;
    let before = [2, connection, 0x20, length + 4, 0, length, 0, 6, 0];
    [&before, message].concat()
}

fn device(wires: &Wires) -> Hci<&Wires> {
    let hci = Hci::new(wires).for_device();
    hci.allow_pairing_until(Instant::MAX);
    hci
}

/// Everything that the host gets now.
fn all(hci: &Hci<&Wires>) -> Vec<Vec<u8>> {
    let next = || read(hci).map(Result::unwrap);
    let packets = std::iter::from_fn(|| next().or_else(next));
    packets.collect()
}

fn use_key(hci: &Hci<&Wires>, key: u8) {
    write(hci, &LeLongTermKeyRequestReply::new(phone(), [key; 16]));
}

#[test]
fn the_key_of_a_connection_is_the_one_that_encrypts_it() {
    let wires = Wires::default();
    let hci = device(&wires);
    use_key(&hci, 7);
    assert!(hci.uses_key(&[7; 16]));
    assert_eq!(hci.key_of(phone()), None, "not encrypted yet");
    wires.arrives(&DONE);
    all(&hci);
    assert_eq!(hci.key_of(phone()), Some([7; 16]));
    assert_eq!(hci.key_of(ConnHandle::new(2)), None);

    // It changes the key.
    use_key(&hci, 8);
    assert_eq!(hci.key_of(phone()), None);
    wires.arrives(&[4, 0x30, 3, 0, 1, 0]);
    all(&hci);
    assert_eq!(hci.key_of(phone()), Some([8; 16]));

    // It pairs. Until that is over, nobody knows whose key it is.
    wires.arrives(&message(1, &PAIR));
    assert_eq!(all(&hci).len(), 1);
    assert_eq!(hci.pairing(), Some(phone()));
    assert_eq!(hci.key_of(phone()), None);
    wires.arrives(&message(1, &[5, 8]));
    all(&hci);
    assert_eq!(hci.pairing(), None);

    wires.arrives(&[4, 0x05, 4, 0, 1, 0, 0x13]);
    all(&hci);
    assert_eq!(hci.key_of(phone()), None);
    assert!(!hci.uses_key(&[8; 16]));
}

#[test]
fn encryption_that_failed_gives_no_key() {
    for event in [[4, 0x08, 4, 6, 1, 0, 0], [4, 0x08, 4, 0, 1, 0, 0]] {
        let wires = Wires::default();
        let hci = device(&wires);
        use_key(&hci, 7);
        wires.arrives(&event);
        assert!(all(&hci).is_empty());
        assert_eq!(hci.key_of(phone()), None);
    }
}

#[test]
fn before_a_stored_key_counts_the_host_forgets_the_last_pairing() {
    let wires = Wires::default();
    let hci = device(&wires);
    wires.arrives(&DONE);
    let expected = [message(1, &[0x0E, 0]), DONE.to_vec()];
    assert_eq!(all(&hci), expected);
}

#[test]
fn the_host_hears_of_the_address_that_a_phone_shows() {
    let wires = Wires::default();
    let hci = device(&wires);
    for (kind, last, changes) in [(1, 0x7F, true), (1, 0xFF, false), (0, 0x7F, false)] {
        let address = [1, 2, 3, 4, 5, last];
        let rest = [24, 0, 0, 0, 144, 1, 0];
        let event = |head: [u8; 9], more: &[u8]| [&head, &address[..], more, &rest].concat();
        wires.arrives(&event([4, 0x3E, 19, 1, 0, 1, 0, 1, kind], &[]));
        let shown = if changes { address } else { [0; 6] };
        let expected = event(
            [4, 0x3E, 31, 10, 0, 1, 0, 1, kind],
            &[[0; 6], shown].concat(),
        );
        assert_eq!(all(&hci), [expected]);
    }
}

#[test]
fn a_controller_that_cannot_tell_addresses_is_no_error() {
    let wires = Wires::default();
    let hci = device(&wires);
    for command in [0x2029_u16, 0x202D] {
        let [low, high] = command.to_le_bytes();
        let done = [4, 0x0E, 4, 1, low, high, 0];
        // The two ways in which a controller can refuse.
        for refused in [[4, 0x0E, 4, 1, low, high, 1], [4, 0x0F, 4, 1, 1, low, high]] {
            wires.arrives(&refused);
            assert_eq!(all(&hci), [done]);
        }
    }
}

#[test]
fn nothing_goes_on_until_a_claim_is_answered() {
    for is_true in [false, true] {
        let wires = Wires::default();
        let hci = device(&wires);
        hci.ask_about_claims();
        wires.arrives(&message(1, &PAIR));
        all(&hci);
        // The last message of the device before the phone encrypts.
        let check = [&[17, 0, 6, 0, 0x0D][..], &[1; 16]].concat();
        let acl = AclPacket::new(
            phone(),
            AclPacketBoundary::FirstNonFlushable,
            AclBroadcastFlag::PointToPoint,
            &check,
        );
        write(&hci, &acl);
        use_key(&hci, 7);
        wires.arrives(&DONE);
        assert_eq!(all(&hci), [DONE]);
        wires.arrives(&message(1, &[&[8][..], &[3; 16]].concat()));
        let address = [9, 1, 1, 2, 3, 4, 5, 0xC6];
        wires.arrives(&message(1, &address));
        let next = [4, 0x13, 5, 1, 2, 0, 1, 0];
        wires.arrives(&next);
        assert_eq!(all(&hci).len(), 1, "only the key for changing addresses");
        let claim = hci.claim().unwrap();
        assert_eq!(claim.connection, phone());
        assert!(claim.is_random);
        assert_eq!(claim.address, address[2..]);
        assert_eq!(claim.resolving_key, [3; 16]);
        assert!(hci.key_of(phone()).is_none());

        hci.answer_claim(is_true);
        assert!(hci.claim().is_none());
        let first = if is_true { &address[..] } else { &[5, 8] };
        assert_eq!(all(&hci), [message(1, first), next.to_vec()]);
        assert_eq!(hci.key_of(phone()), Some([7; 16]));
    }
}
