//! The share of each phone, and the end of one that takes nothing. With the real host above it, this is tested in
//! `crates/auris/tests/stuck_phones.rs`.

use super::*;
use crate::pairing::{End, Go};

/// A message about values that asks for one, and one that writes a value and wants no answer.
const READ: [u8; 3] = [0x0A, 3, 0];
const WRITE: [u8; 4] = [0x52, 3, 0, 1];

fn phone(number: u8) -> ConnHandle {
    ConnHandle::new(number.into())
}

fn stuck(number: u8) -> Option<End> {
    Some(End {
        connection: phone(number),
        is_stuck: true,
    })
}

/// A device with so many phones, numbered from 1, and a controller with so many places.
fn device(wires: &Wires, phones: u8, places: u8, unread: u8) -> Hci<&Wires> {
    let hci = Hci::new(wires).for_device(phones, unread);
    wires.arrives(&[4, 0x0E, 7, 1, 2, 0x20, 0, 251, 0, places]);
    let expected = [4, 0x0E, 7, 1, 2, 0x20, 0, 251, 0, 255].to_vec();
    assert_eq!(read(&hci), Some(Ok(expected)), "the host never waits");
    for number in 1..=phones {
        let mut connected = [0; 34];
        connected[..6].copy_from_slice(&[4, 0x3E, 31, 10, 0, number]);
        wires.arrives(&connected);
        assert!(read(&hci).is_some());
    }
    hci.look(|_| true);
    hci
}

/// The host sends a packet to this phone. `None` if it has to wait.
fn send(hci: &Hci<&Wires>, to: u8) -> Option<Result<(), Error>> {
    let answer = [1, 0, 4, 0, 0x13];
    let first = AclPacketBoundary::FirstNonFlushable;
    let packet = AclPacket::new(phone(to), first, AclBroadcastFlag::PointToPoint, &answer);
    poll(hci.write(&packet))
}

fn has_room(hci: &Hci<&Wires>, phone: u8) -> [bool; 2] {
    let mut cx = Context::from_waker(Waker::noop());
    let phone = self::phone(phone);
    [false, true].map(|is_answer| hci.poll_room(&mut cx, phone, is_answer).is_ready())
}

/// The controller says how many packets the phones have taken.
fn take(wires: &Wires, hci: &Hci<&Wires>, taken: &[(u8, u8)]) {
    let count = taken.len() as u8;
    let mut event = vec![4, 0x13, 1 + 4 * count, count];
    for (phone, packets) in taken {
        event.extend([*phone, 0, *packets, 0]);
    }
    wires.arrives(&event);
    assert_eq!(read(hci), Some(Ok(event)));
}

/// The phone sends this. Says whether the host gets it as it is.
fn says(wires: &Wires, hci: &Hci<&Wires>, from: u8, message: &[u8]) -> bool {
    let length = message.len() as u8;
    let head = [2, from, 0x20, length + 4, 0, length, 0, 4, 0];
    let packet = [&head, message].concat();
    wires.arrives(&packet);
    read(hci) == Some(Ok(packet))
}

#[test]
fn each_phone_has_its_share_of_the_places() {
    // Phones, places, and what one phone gets.
    for (phones, places, share) in [
        (1, 10, 10_usize),
        (2, 10, 5),
        (3, 10, 3),
        (4, 12, 3),
        (2, 0xFF, 127),
    ] {
        let wires = Wires::default();
        let hci = device(&wires, phones, places, 8);
        for held in 0..share {
            // The program stops before, and first with news.
            assert_eq!(has_room(&hci, 1), [held + 2 < share, held + 1 < share]);
            assert_eq!(send(&hci, 1), Some(Ok(())));
        }
        assert_eq!(wires.sent().len(), share);
        assert_eq!(hci.to_end(), None);
        if phones > 1 {
            assert_eq!(has_room(&hci, 2), [true; 2]);
        }
        // The host itself has one more, so the phone asks without waiting.
        assert_eq!(send(&hci, 1), Some(Ok(())), "the host does not wait");
        assert!(wires.sent().is_empty(), "it is dropped");
        assert_eq!(hci.to_end(), stuck(1));
        assert_eq!(has_room(&hci, 1), [true; 2], "nobody waits for it");
        if phones > 1 {
            assert_eq!(send(&hci, 2), Some(Ok(())));
            assert_eq!(wires.sent().len(), 1);
        }
        assert_eq!(hci.to_end(), None);
    }
}

#[test]
fn what_the_phones_have_taken_is_free_again() {
    let wires = Wires::default();
    let hci = device(&wires, 2, 10, 8);
    for _ in 0..4 {
        assert_eq!(send(&hci, 1), Some(Ok(())));
        assert_eq!(send(&hci, 2), Some(Ok(())));
    }
    assert_eq!(has_room(&hci, 1), [false; 2]);
    assert_eq!(has_room(&hci, 2), [false; 2]);
    // One event for both.
    take(&wires, &hci, &[(1, 1), (2, 3)]);
    assert_eq!(has_room(&hci, 1), [false, true]);
    assert_eq!(has_room(&hci, 2), [true; 2]);
    // More than there were, and a phone that is not there.
    take(&wires, &hci, &[(1, 200), (9, 1)]);
    assert_eq!(has_room(&hci, 1), [true; 2]);
    // The next phone with the same number has all of its share.
    for _ in 0..3 {
        assert_eq!(send(&hci, 1), Some(Ok(())));
    }
    let mut connected = [0; 34];
    connected[..6].copy_from_slice(&[4, 0x3E, 31, 10, 0, 1]);
    wires.arrives(&[4, 0x05, 4, 0, 1, 0, 0x13]);
    wires.arrives(&connected);
    assert!(read(&hci).is_some() && read(&hci).is_some());
    assert_eq!(has_room(&hci, 1), [true; 2]);
}

#[test]
fn with_too_few_places_a_packet_waits() {
    let wires = Wires::default();
    let hci = device(&wires, 2, 2, 8);
    assert_eq!(send(&hci, 1), Some(Ok(())));
    assert_eq!(send(&hci, 1), Some(Ok(())));
    assert_eq!(send(&hci, 2), None);
    assert_eq!(wires.sent().len(), 2);
    take(&wires, &hci, &[(1, 1)]);
    assert_eq!(send(&hci, 2), Some(Ok(())));
    assert_eq!(hci.to_end(), None, "nobody has done anything wrong");
}

struct Woken(AtomicBool);
impl std::task::Wake for Woken {
    fn wake(self: Arc<Self>) {
        self.0.store(true, SeqCst);
    }
}

#[test]
fn whoever_waits_for_a_place_is_woken() {
    let wires = Wires::default();
    let hci = device(&wires, 2, 2, 8);
    assert_eq!(send(&hci, 1), Some(Ok(())));
    assert_eq!(send(&hci, 1), Some(Ok(())));
    let [host, program] = [0, 1].map(|_| Arc::new(Woken(AtomicBool::new(false))));
    let wakers = [&host, &program].map(|woken| Waker::from(woken.clone()));
    let mut cx = Context::from_waker(&wakers[0]);
    let packet = [2, 2, 0, 1, 0, 0];
    assert!(hci.poll_write(&mut cx, &packet).is_pending());
    let mut cx = Context::from_waker(&wakers[1]);
    assert!(hci.poll_room(&mut cx, phone(1), true).is_pending());
    assert!(!host.0.load(SeqCst) && !program.0.load(SeqCst));
    take(&wires, &hci, &[(1, 1)]);
    assert!(host.0.load(SeqCst) && program.0.load(SeqCst));
}

#[test]
fn the_program_sends_one_message_in_each_turn() {
    let wires = Wires::default();
    let hci = device(&wires, 2, 10, 8);
    hci.is_queued(phone(1));
    assert_eq!(has_room(&hci, 1), [false; 2]);
    assert_eq!(has_room(&hci, 2), [true; 2]);
    // The host waits for the driver, so the message is still in its queue.
    wires.busy.set(true);
    assert_eq!(send(&hci, 2), None);
    hci.has_turn();
    assert_eq!(has_room(&hci, 1), [false; 2]);
    wires.busy.set(false);
    assert_eq!(send(&hci, 2), Some(Ok(())));
    hci.has_turn();
    assert_eq!(has_room(&hci, 1), [true; 2]);
}

#[test]
fn a_phone_that_takes_nothing_has_to_go() {
    let pairing = Pairing::new();
    let at = |ms| Instant::from_millis(100_000 + ms);
    let hold = LONGEST_HOLD.as_millis();
    pairing.change_limits(|limits| (limits.phones, limits.places) = (2, 10));
    let phones = [1, 2].map(|number| handle(number, 0));
    phones
        .iter()
        .for_each(|&[low, high]| pairing.connected(low, high));
    let look = |ms| pairing.look(at(ms), |_| true);
    assert!(!look(0));
    assert_eq!(pairing.until(), None, "nobody has to take anything");

    pairing.has_place(phones[0], at(0));
    pairing.has_place(phones[1], at(10));
    // More for the first phone gives it no more time.
    pairing.has_place(phones[0], at(3_000));
    assert_eq!(pairing.until(), Some(at(hold)));
    // The second one takes something, but not all.
    pairing.has_place(phones[1], at(3_000));
    pairing.taken(&[4, 0x13, 5, 1, 2, 0, 1, 0], at(3_500));
    assert!(!look(hold - 1));
    assert_eq!(pairing.take_end(), None);
    assert!(look(hold));
    assert_eq!(pairing.take_end(), stuck(1));
    assert_eq!(pairing.take_end(), None);
    assert!(!look(hold + 1), "once is enough");
    assert_eq!(pairing.until(), Some(at(3_500 + hold)));
    // It takes the rest, and can be quiet for as long as it likes.
    pairing.taken(&[4, 0x13, 5, 1, 2, 0, 1, 0], at(3_501 + hold));
    assert_eq!(pairing.until(), None);
    assert!(!look(1_000_000));
    // And after that, it has the whole time again.
    pairing.has_place(phones[1], at(1_000_000));
    assert_eq!(pairing.until(), Some(at(1_000_000 + hold)));
}

#[test]
fn a_phone_asks_no_more_than_the_program_can_read() {
    let wires = Wires::default();
    let hci = device(&wires, 2, 10, 5);
    // What wants no answer is only lost, and leaves two places for questions.
    for number in 0..10 {
        assert_eq!(says(&wires, &hci, 1, &WRITE), number < 3);
    }
    assert!(says(&wires, &hci, 1, &READ));
    assert!(says(&wires, &hci, 1, &READ));
    // The other phone has its own.
    assert!(says(&wires, &hci, 2, &WRITE));
    // What the host answers does not count.
    assert!(says(&wires, &hci, 1, &[2, 23, 0]));
    // The program reads one, and then there is room for one.
    hci.has_read(phone(1), false);
    assert!(says(&wires, &hci, 1, &READ));
    assert_eq!(hci.to_end(), None);
    assert!(!says(&wires, &hci, 1, &READ));
    assert_eq!(hci.to_end(), stuck(1));
    assert_eq!(hci.to_end(), None);
    // Nothing more comes from it, but the other one goes on.
    assert!(!says(&wires, &hci, 1, &READ));
    assert!(says(&wires, &hci, 2, &READ));
    // The host may have dropped something itself. If nothing is left to read, all places are free.
    hci.has_read(phone(2), true);
    for _ in 0..5 {
        assert!(says(&wires, &hci, 2, &READ));
    }
    assert_eq!(hci.to_end(), None);
}

#[test]
fn a_lost_answer_ends_the_connection() {
    let wires = Wires::default();
    let hci = device(&wires, 2, 10, 8);
    hci.has_lost(phone(2));
    assert_eq!(hci.to_end(), stuck(2));
    // What the host still has for it goes nowhere.
    assert_eq!(send(&hci, 2), Some(Ok(())));
    assert!(wires.sent().is_empty());
}

#[test]
fn a_short_event_about_packets_is_no_panic() {
    let pairing = Pairing::new();
    let event = [4, 0x13, 5, 1, 1, 0, 1, 0];
    for length in 0..event.len() {
        pairing.taken(&event[..length], Instant::MIN);
    }
    assert!(pairing.arrives(&mut [2, 1, 0x20, 0, 0]) == Go::On);
}

#[test]
fn a_program_that_is_no_device_sees_the_places_of_the_controller() {
    let wires = Wires::default();
    let hci = Hci::new(&wires);
    let answer = [4, 0x0E, 7, 1, 2, 0x20, 0, 251, 0, 10].to_vec();
    wires.arrives(&answer);
    assert_eq!(read(&hci), Some(Ok(answer)));
    for _ in 0..100 {
        assert_eq!(send(&hci, 1), Some(Ok(())));
    }
}
