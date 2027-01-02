//! The share of each phone, and the end of one that takes nothing. With the real host above it, this is tested in
//! `crates/auris/tests/stuck_phones.rs`.

use super::*;
use crate::{
    packets::MOST_WAITING,
    pairing::{End, Go, Heard},
};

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
    // The host has read all reports before each look.
    let look = |ms| {
        pairing.look(at(ms), |_| true);
        pairing.has_read(true);
        pairing.look(at(ms), |_| true)
    };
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
fn a_phone_is_not_late_before_all_reports_are_read() {
    let hold = LONGEST_HOLD.as_millis();
    let at = |ms| Instant::from_millis(100_000 + ms);
    let [first, second] = [1, 2].map(|number| handle(number, 0));
    for reads in [0, 1, MOST_WAITING - 1] {
        let pairing = Pairing::new();
        for [low, high] in [first, second] {
            pairing.connected(low, high);
        }
        let look = |ms| pairing.look(at(ms), |_| true);
        pairing.has_place(first, at(0));
        // The program was busy for a long time. The reader has to be woken, but nobody ends yet.
        assert!(look(hold + 500));
        assert_eq!(
            pairing.until(),
            None,
            "no time in the past, or it never sleeps"
        );
        for _ in 0..reads {
            pairing.has_read(false);
            assert!(!look(hold + 500));
        }
        assert_eq!(pairing.take_end(), None);
        // Then the report comes, and the phone has the whole time again.
        pairing.taken(&[4, 0x13, 5, 1, 1, 0, 1, 0], at(hold + 500));
        pairing.has_read(true);
        assert!(!look(hold + 500));
        pairing.has_place(first, at(hold + 600));
        assert!(!look(2 * hold));
        assert_eq!(pairing.take_end(), None);
        // This time no report comes.
        assert!(look(2 * hold + 600));
        pairing.has_read(true);
        assert!(look(2 * hold + 600));
        assert_eq!(pairing.take_end(), stuck(1));
        // Another phone that sends without a pause cannot put it off for ever.
        pairing.has_place(second, at(0));
        assert!(look(3 * hold));
        for _ in 0..MOST_WAITING {
            assert_eq!(pairing.take_end(), None);
            pairing.has_read(false);
        }
        assert!(look(3 * hold));
        assert_eq!(pairing.take_end(), stuck(2));
    }
}

#[test]
fn more_places_stay_free_while_a_phone_pairs() {
    for (phones, places, share) in [(1, 10, 10_usize), (2, 10, 5), (3, 10, 3), (4, 12, 3)] {
        let wires = Wires::default();
        let hci = device(&wires, phones, places, 8);
        hci.allow_pairing_until(Instant::MAX);
        let start = [2, 1, 0x20, 11, 0, 7, 0, 6, 0, 1, 3, 0, 0x2D, 16, 1, 1];
        wires.arrives(&start);
        assert_eq!(read(&hci), Some(Ok(start.to_vec())));
        for held in 0..share {
            // Two packets of the pairing still fit after the last answer, and an answer after the last news.
            assert_eq!(has_room(&hci, 1), [held + 3 < share, held + 2 < share]);
            assert_eq!(send(&hci, 1), Some(Ok(())));
        }
        if phones > 1 {
            assert_eq!(has_room(&hci, 2), [true; 2], "it does not pair");
        }
        take(&wires, &hci, &[(1, share as u8)]);

        // Whoever waits for the end of the pairing is woken.
        assert_eq!(has_room(&hci, 1), [share > 3, true]);
        hci.has_turn();
        let program = Arc::new(Woken(AtomicBool::new(false)));
        let waker = Waker::from(program.clone());
        if share == 3 {
            let mut cx = Context::from_waker(&waker);
            assert!(hci.poll_room(&mut cx, phone(1), false).is_pending());
        }
        let failed = [2, 1, 0x20, 6, 0, 2, 0, 6, 0, 5, 8];
        wires.arrives(&failed);
        assert_eq!(read(&hci), Some(Ok(failed.to_vec())));
        hci.has_turn();
        assert_eq!(program.0.load(SeqCst), share == 3);
        assert_eq!(has_room(&hci, 1), [true; 2]);
    }
}

#[test]
fn nothing_is_added_to_a_queue_that_does_not_move() {
    let wires = Wires::default();
    let hci = device(&wires, 2, 2, 8);
    assert_eq!(send(&hci, 1), Some(Ok(())));
    assert_eq!(send(&hci, 1), Some(Ok(())));
    // The host waits for a place, and events of the controller do not change that.
    let host = Arc::new(Woken(AtomicBool::new(false)));
    let waker = Waker::from(host.clone());
    let mut cx = Context::from_waker(&waker);
    let packet = [2, 2, 0, 1, 0, 0];
    assert!(hci.poll_write(&mut cx, &packet).is_pending());
    for _ in 0..3 {
        let event = [4, 0x13, 1, 0];
        wires.arrives(&event);
        assert_eq!(read(&hci), Some(Ok(event.to_vec())));
        assert!(host.0.swap(false, SeqCst));
        hci.has_turn();
        assert_eq!(has_room(&hci, 2), [false; 2]);
    }
    let program = Arc::new(Woken(AtomicBool::new(false)));
    let woken = Waker::from(program.clone());
    let mut to_program = Context::from_waker(&woken);
    assert!(hci.poll_room(&mut to_program, phone(2), true).is_pending());
    take(&wires, &hci, &[(1, 1)]);
    assert!(hci.poll_write(&mut cx, &packet).is_ready());
    program.0.store(false, SeqCst);
    assert!(hci.poll_room(&mut to_program, phone(2), true).is_pending());
    hci.has_turn();
    assert!(program.0.load(SeqCst));
    assert_eq!(has_room(&hci, 2), [false, true]);
}

#[test]
fn the_host_reads_nothing_while_the_driver_takes_nothing() {
    let wires = Wires::default();
    let hci = device(&wires, 2, 10, 8);
    wires.busy.set(true);
    let mut cx = Context::from_waker(Waker::noop());
    let packet = [2, 2, 0, 1, 0, 0];
    assert!(hci.poll_write(&mut cx, &packet).is_pending());
    let question = [2, 1, 0x20, 7, 0, 3, 0, 4, 0, 2, 23, 0];
    wires.arrives(&question);
    let reader = Arc::new(Woken(AtomicBool::new(false)));
    let waker = Waker::from(reader.clone());
    let mut rx = [0; 259];
    let mut read_now = || {
        let mut cx = Context::from_waker(&waker);
        hci.poll_read(&mut cx, &mut rx)
    };
    assert!(read_now().is_pending());
    assert!(!reader.0.load(SeqCst));
    wires.busy.set(false);
    assert!(hci.poll_write(&mut cx, &packet).is_ready());
    assert!(reader.0.load(SeqCst));
    assert_eq!(read_now(), Poll::Ready(Ok(question.len())));
}

#[test]
fn a_host_that_starts_again_reads() {
    let wires = Wires::default();
    let hci = device(&wires, 2, 10, 8);
    wires.busy.set(true);
    let mut cx = Context::from_waker(Waker::noop());
    // The host is dropped while the driver has no room.
    let packet = [2, 1, 0, 1, 0, 0];
    assert!(hci.poll_write(&mut cx, &packet).is_pending());
    wires.busy.set(false);
    write(&hci, &Reset::new());
    let answer = [4, 0x0E, 4, 1, 3, 0x0C, 0];
    wires.arrives(&answer);
    assert!(hci.poll_read(&mut cx, &mut [0; 259]).is_ready());
}

#[test]
fn a_message_about_settings_has_one_signal() {
    let wires = Wires::default();
    let hci = device(&wires, 2, 10, 8);
    let arrives = |flags: u8, bytes: &[u8]| {
        let packet = [&[2, 1, flags, bytes.len() as u8, 0], bytes].concat();
        wires.arrives(&packet);
        let read = read(&hci)?.unwrap();
        // The host takes nothing on channel 0.
        Some(flags == 0x10 || read[7..9] == packet[7..9])
    };
    let good: [&[u8]; 4] = [
        &[4, 0, 5, 0, 0x7F, 1, 0, 0],
        &[6, 0, 5, 0, 0x13, 1, 2, 0, 0, 0],
        // The rest comes later.
        &[8, 0, 5, 0, 0x16, 1, 4, 0],
        &[8, 0, 5, 0, 0x16, 1, 4, 0, 1],
    ];
    for bytes in good {
        assert_eq!(arrives(0x20, bytes), Some(true), "{bytes:?}");
        let missing = usize::from(bytes[0]) + 4 - bytes.len();
        if missing > 0 {
            assert_eq!(arrives(0x10, &[0; 4][..missing]), Some(true));
        }
    }
    let bad: [&[u8]; 6] = [
        &[8, 0, 5, 0, 0x7F, 1, 0, 0, 0x7F, 2, 0, 0],
        // The second one comes later, and the first one is not whole.
        &[8, 0, 5, 0, 0x7F, 1, 0, 0],
        &[12, 0, 5, 0, 0x16, 1, 4, 0, 1],
        // Longer than the message, too short, and cut before its length.
        &[4, 0, 5, 0, 0x7F, 1, 9, 0],
        &[0, 0, 5, 0],
        &[4, 0, 5, 0, 0x7F, 1],
    ];
    for bytes in bad {
        assert_eq!(arrives(0x20, bytes), Some(false), "{bytes:?}");
        // The host would end the connection for the rest of a message that it does not know.
        assert_eq!(arrives(0x10, &[0x7F, 2, 0, 0]), None, "{bytes:?}");
    }
    assert_eq!(hci.to_end(), None);
}

#[test]
fn every_message_of_a_device_fits_into_one_packet() {
    let wires = Wires::default();
    let hci = device(&wires, 2, 10, 8);
    for (asked, agreed) in [
        (0, 23),
        (23, 23),
        (246, 246),
        (247, 247),
        (248, 247),
        (517, 247),
    ] {
        let packet = |limit: u16| {
            let [low, high] = limit.to_le_bytes();
            vec![2, 1, 0x20, 7, 0, 3, 0, 4, 0, 2, low, high]
        };
        wires.arrives(&packet(asked));
        assert_eq!(read(&hci), Some(Ok(packet(agreed))));
    }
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

#[test]
fn when_a_phone_was_last_heard() {
    let pairing = Pairing::new();
    let at = |ms| Instant::from_millis(100_000_u64 + ms);
    let heard = |at, is_over| Some(Heard { at, is_over });
    let packet = |from| [2, from, 0x20, 7, 0, 3, 0, 4, 0, 0x0A, 3, 0];
    assert_eq!(pairing.heard([1, 0]), None);
    pairing.connected(1, 0);
    pairing.connected(2, 0);
    assert_eq!(pairing.heard([1, 0]), heard(Instant::now(), false));
    pairing.data(&mut packet(1), at(10), false);
    pairing.data(&mut packet(2), at(20), false);
    assert_eq!(pairing.heard([1, 0]), heard(at(10), false));

    // It takes packets. A report about none says nothing about the phone.
    pairing.taken(&[4, 0x13, 5, 1, 1, 0, 1, 0], at(30));
    assert_eq!(pairing.heard([1, 0]), heard(at(30), false));
    pairing.taken(&[4, 0x13, 5, 1, 1, 0, 0, 0], at(40));
    assert_eq!(pairing.heard([1, 0]), heard(at(30), false));

    // It ends, and then another phone gets the number.
    pairing.event(&[4, 0x05, 4, 0, 1, 0, 8]);
    assert!(pairing.take_pause(), "the program has a turn before that");
    assert_eq!(pairing.heard([1, 0]), heard(at(30), true));
    assert_eq!(pairing.heard([2, 0]), heard(at(20), false));
    pairing.connected(1, 0);
    assert_eq!(pairing.heard([1, 0]), heard(Instant::now(), false));
    pairing.reset();
    assert_eq!(pairing.heard([1, 0]), None);
}
