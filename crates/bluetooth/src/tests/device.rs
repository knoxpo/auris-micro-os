//! What a device does about phones that pair and encrypt. With the real host above it, it is tested in
//! `crates/auris/tests/stored_keys.rs`.

use bt_hci::{
    cmd::{le::LeLongTermKeyRequestReply, link_control::Disconnect},
    param::DisconnectReason,
};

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

/// A device with one phone.
pub(super) fn device(wires: &Wires) -> Hci<&Wires> {
    let hci = Hci::new(wires).for_device(1, 8);
    hci.allow_pairing_until(Instant::MAX);
    let mut connected = [0; 34];
    connected[..6].copy_from_slice(&[4, 0x3E, 31, 10, 0, 1]);
    wires.arrives(&connected);
    assert_eq!(all(&hci).len(), 1);
    hci
}

/// A phone pairs, up to the last message of the device before the encryption.
fn begins_to_pair(wires: &Wires, hci: &Hci<&Wires>) {
    wires.arrives(&message(1, &PAIR));
    all(hci);
    let check = [&[17, 0, 6, 0, 0x0D][..], &[1; 16]].concat();
    let acl = AclPacket::new(
        phone(),
        AclPacketBoundary::FirstNonFlushable,
        AclBroadcastFlag::PointToPoint,
        &check,
    );
    write(hci, &acl);
    use_key(hci, 7);
}

/// Everything that the host gets now.
fn all(hci: &Hci<&Wires>) -> Vec<Vec<u8>> {
    let next = || read(hci).map(Result::unwrap);
    let packets = std::iter::from_fn(|| next().or_else(next));
    packets.collect()
}

/// What the host gets without another turn.
fn once(hci: &Hci<&Wires>) -> Option<Vec<u8>> {
    let mut rx = [0; 259];
    let mut cx = Context::from_waker(Waker::noop());
    let is_there = pin!(hci.read(&mut rx)).poll(&mut cx).is_ready();
    is_there.then(|| rx[..3 + rx[2] as usize].into())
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
    // Nothing may happen between the two.
    wires.arrives(&DONE);
    assert_eq!(read(&hci), Some(Ok(expected[0].clone())));
    assert_eq!(once(&hci), Some(expected[1].clone()));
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
        assert_eq!(all(&hci), [&expected[..]]);
        // The same if the controller sends the longer event, and does not say what was shown.
        let longer = [4, 0x3E, 31, 10, 0, 1, 0, 1, kind];
        wires.arrives(&event(longer, &[0; 12]));
        assert_eq!(all(&hci), [expected]);
        // If it does say that, it stays.
        let told = event(longer, &[[0; 6], [9; 6]].concat());
        wires.arrives(&told);
        assert_eq!(all(&hci), [told]);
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
        begins_to_pair(&wires, &hci);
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

#[test]
fn a_controller_that_refuses_a_key_is_no_error() {
    let wires = Wires::default();
    let hci = device(&wires);
    let done = [4, 0x0E, 6, 1, 0x1A, 0x20, 0, 0, 0].to_vec();
    // The two ways in which it can refuse.
    for refused in [
        &[4, 0x0E, 6, 1, 0x1A, 0x20, 2, 1, 0][..],
        &[4, 0x0F, 4, 2, 1, 0x1A, 0x20],
    ] {
        wires.arrives(refused);
        assert_eq!(all(&hci), std::slice::from_ref(&done));
    }
    let good = [4, 0x0E, 6, 1, 0x1A, 0x20, 0, 1, 0];
    wires.arrives(&good);
    assert_eq!(all(&hci), [good]);
}

#[test]
fn the_host_hears_nothing_of_encryption_when_a_connection_ends() {
    // The host ends it, because of a command or not, or has no place for it.
    for how in 0..3 {
        let wires = Wires::default();
        let hci = device(&wires);
        if how > 0 {
            hci.served(phone());
        }
        wires.arrives(&DONE);
        assert_eq!(once(&hci), None, "the program has its turn first");
        match how {
            1 => hci.look(|_| false),
            _ => write(
                &hci,
                &Disconnect::new(phone(), DisconnectReason::RemoteUserTerminatedConn),
            ),
        }
        assert!(all(&hci).is_empty());
        assert_eq!(hci.key_of(phone()), None);
        // The next connection has the same number, and is not ending.
        let gone = [4, 0x05, 4, 0, 1, 0, 0x13];
        let connected = [&[4, 0x3E, 31, 10, 0, 1][..], &[0; 28]].concat();
        wires.arrives(&gone);
        wires.arrives(&connected);
        assert_eq!(all(&hci), [gone.to_vec(), connected]);
        hci.look(|_| false);
        wires.arrives(&DONE);
        assert_eq!(all(&hci).len(), 2, "the program has not taken it yet");
    }
}

#[test]
fn a_phone_that_is_dropped_while_it_pairs_leaves_nothing() {
    let failed = [4, 0x08, 4, 6, 1, 0, 0];
    let address = [9, 1, 1, 2, 3, 4, 5, 0xC6];
    // The program drops it just when its encryption, or its address, has come.
    for tells_address in [false, true] {
        let wires = Wires::default();
        let hci = device(&wires);
        hci.ask_about_claims();
        begins_to_pair(&wires, &hci);
        wires.arrives(&DONE);
        if tells_address {
            assert_eq!(all(&hci), [DONE]);
            wires.arrives(&message(1, &address));
        }
        assert_eq!(once(&hci), None);
        assert_eq!(hci.claim().is_some(), tells_address);
        assert!(hci.give_up(phone()));
        assert!(!hci.give_up(phone()), "it is not pairing any more");
        assert!(hci.claim().is_none());
        assert_eq!(hci.to_end(), None, "the host has to hear it first");
        assert_eq!(all(&hci), [failed]);
        assert_eq!(hci.to_end(), None, "the program has not taken it yet");
        hci.served(phone());
        let end = End {
            connection: phone(),
            is_stuck: false,
        };
        assert_eq!(hci.to_end(), Some(end));
        assert_eq!(hci.to_end(), None);
        assert!(all(&hci).is_empty());
    }
}

#[test]
fn a_connection_that_ends_while_it_pairs_leaves_no_key() {
    let wires = Wires::default();
    let hci = device(&wires);
    begins_to_pair(&wires, &hci);
    assert!(hci.uses_key(&[7; 16]));
    let gone = [4, 0x05, 4, 0, 1, 0, 0x13];
    wires.arrives(&gone);
    assert_eq!(all(&hci), [[4, 0x08, 4, 6, 1, 0, 0], gone]);
    assert!(!hci.uses_key(&[7; 16]));
}
