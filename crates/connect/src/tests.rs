//! How messages are cut, ordered and tried again. Nothing is sealed here. That needs a proof, and is tested with the
//! `auris` package.

use std::{
    cell::{Cell, RefCell},
    future::pending,
    pin::pin,
    task::{Context, Poll, Waker},
};

use auris_bluetooth_device::Key;
use auris_protocol::{Characteristic, Connection, Joiner, Verified, auris::Role, limits};
use embassy_futures::block_on;
use embassy_time::{Duration, Instant};

use crate::{
    Desk, Frame,
    desk::{Ask, Bytes, Said, What},
    sending::{Failed, Line, Outbox, Sending},
};

std::thread_local! {
    static NOW: Cell<u64> = const { Cell::new(0) };
}

/// Each test has only one thread, and nothing interrupts it.
struct OneThread;
critical_section::set_impl!(OneThread);
// SAFETY: a desk here is never used by two threads.
unsafe impl critical_section::Impl for OneThread {
    unsafe fn acquire() -> critical_section::RawRestoreState {
        0
    }
    unsafe fn release(_: critical_section::RawRestoreState) {}
}

/// The time stands still until someone waits for a later one.
struct Clock;
embassy_time_driver::time_driver_impl!(static CLOCK: Clock = Clock);
impl embassy_time_driver::Driver for Clock {
    fn now(&self) -> u64 {
        NOW.get()
    }
    fn schedule_wake(&self, at: u64, waker: &Waker) {
        NOW.set(NOW.get().max(at));
        waker.wake_by_ref();
    }
}

/// Puts the frames together again, and says with which value each message came.
fn joined(sent: &[(Line, Frame)]) -> Vec<(Line, Vec<u8>)> {
    let mut joiner = Joiner::<{ limits::MESSAGE }>::new();
    let whole = |(line, frame): &(Line, Frame)| {
        let message = joiner.put(frame, 0).unwrap();
        message.map(|message| (*line, message.to_vec()))
    };
    sent.iter().filter_map(whole).collect()
}

fn message(length: usize) -> Vec<u8> {
    (0..length).map(|n| n as u8).collect()
}

/// Nobody has proved anything, so nothing is sealed.
fn stranger() -> Connection {
    Connection::new(1, [1, 0], Role::None)
}

fn put<const N: usize>(to: &mut Outbox<N>, message: &[u8]) {
    let written = to.write(&mut stranger(), Characteristic::Reply, true, |_, out| {
        let out = &mut out[..message.len()];
        out.copy_from_slice(message);
        Ok::<_, ()>(Some(out))
    });
    assert_eq!(written, Ok(true));
}

/// Something of each kind waits.
fn both() -> Sending {
    let mut sending = Sending::new();
    put(&mut sending.telemetry, &message(64));
    put(&mut sending.reply, &message(300));
    sending
}

#[test]
fn long_messages_are_cut_to_the_room() {
    for room in [20, 21, 97, 182, 243, 244, 248] {
        for length in [4, 17, 18, 241, 242, 300, 512] {
            let mut sending = Sending::new();
            assert!(sending.is_empty());
            put(&mut sending.reply, &message(length));
            assert!(!sending.is_empty());
            let sent = RefCell::new(Vec::new());
            let notify = async |line, frame: &Frame| {
                sent.borrow_mut().push((line, frame.clone()));
                Ok(true)
            };
            assert_eq!(block_on(sending.send(|| room, notify)), Ok(()));
            assert!(sending.is_empty());
            let sent = sent.into_inner();
            assert!(sent.iter().all(|(_, frame)| frame.len() <= room));
            assert_eq!(joined(&sent), [(Line::Reply, message(length))]);
        }
    }
}

#[test]
fn a_reply_goes_first_and_frames_do_not_mix() {
    let mut sending = both();
    let sent = RefCell::new(Vec::new());
    let notify = async |line, frame: &Frame| {
        sent.borrow_mut().push((line, frame.clone()));
        Ok(true)
    };
    block_on(sending.send(|| 20, notify)).unwrap();
    let expected = [(Line::Reply, message(300)), (Line::Telemetry, message(64))];
    assert_eq!(joined(&sent.into_inner()), expected);
}

#[test]
fn it_goes_on_after_it_was_given_up() {
    let mut sending = both();
    let sent = RefCell::new(Vec::new());
    let mut polls = 0;
    // The host takes a frame only the second time, and each future is dropped after a few polls. What a
    // phone may take in one frame grows meanwhile, but not within a message.
    while !sending.is_empty() {
        let waited = Cell::new(false);
        let notify = async |line, frame: &Frame| {
            if !waited.replace(true) {
                embassy_futures::yield_now().await;
            }
            sent.borrow_mut().push((line, frame.clone()));
            waited.set(sent.borrow().len() % 3 == 0);
            Ok(true)
        };
        let room = move || 20 + polls;
        let mut future = pin!(sending.send(room, notify));
        for _ in 0..2 {
            let poll = future
                .as_mut()
                .poll(&mut Context::from_waker(Waker::noop()));
            if let Poll::Ready(result) = poll {
                assert_eq!(result, Ok(()));
                break;
            }
        }
        polls += 1;
        assert!(polls < 1000);
    }
    let sent = sent.into_inner();
    assert!(polls > 2, "it was never given up");
    assert_eq!(sent[1].1.len(), 20);
    let expected = [(Line::Reply, message(300)), (Line::Telemetry, message(64))];
    assert_eq!(joined(&sent), expected);
}

#[test]
fn it_tries_again_until_the_limit() {
    // The time counts for each frame, and not for the whole message.
    let mut sending = both();
    let (sent, tries) = (RefCell::new(Vec::new()), Cell::new(0));
    let start = Instant::now();
    let notify = async |line, frame: &Frame| {
        tries.set(tries.get() + 1);
        if tries.get() % 400 != 0 {
            return Err(());
        }
        sent.borrow_mut().push((line, frame.clone()));
        Ok(true)
    };
    assert_eq!(block_on(sending.send(|| 182, notify)), Ok(()));
    assert_eq!(joined(&sent.into_inner()).len(), 2);
    assert!(start.elapsed() > Duration::from_secs(11));

    // No memory for ever, and a queue that is full for ever.
    for full in [false, true] {
        let mut sending = both();
        let start = Instant::now();
        let notify = async |_, _: &Frame| match full {
            true => pending().await,
            false => Err(()),
        };
        assert_eq!(block_on(sending.send(|| 20, notify)), Err(Failed::Stuck));
        assert_eq!(start.elapsed(), Duration::from_secs(5));
    }
}

/// Otherwise a program that looks at other things now and then would wait for ever.
#[test]
fn giving_up_does_not_start_the_time_again() {
    let mut sending = both();
    let start = NOW.get();
    for n in 0..30 {
        let now = start + n * Duration::from_millis(300).as_ticks();
        let mut context = Context::from_waker(Waker::noop());
        NOW.set(now);
        let mut future = pin!(sending.send(|| 20, async |_, _: &Frame| pending().await));
        // The first time a timer is never over. It moves the clock.
        assert!(future.as_mut().poll(&mut context).is_pending());
        NOW.set(now);
        let poll = future.as_mut().poll(&mut context);
        if poll.is_ready() {
            assert_eq!(poll, Poll::Ready(Err(Failed::Stuck)));
            assert_eq!(n, 17, "after 5.1 s");
            return;
        }
    }
    panic!("it never ends");
}

#[test]
fn nothing_waits_for_a_phone_that_does_not_listen() {
    let mut sending = both();
    let tries = Cell::new(0);
    let notify = async |_, _: &Frame| {
        tries.set(tries.get() + 1);
        Ok(false)
    };
    assert_eq!(block_on(sending.send(|| 20, notify)), Ok(()));
    assert!(sending.is_empty());
    assert_eq!(tries.get(), 2, "one frame of each message");
}

#[test]
fn a_program_can_have_nothing_to_send() {
    let mut sending = Sending::new();
    let connection = &mut stranger();
    let mut write = |listens, written: Result<Option<usize>, &'static str>| {
        let on = Characteristic::Reply;
        let write = sending.reply.write(connection, on, listens, |_, out| {
            Ok(written?.map(|length| &out[..length]))
        });
        (write, sending.is_empty())
    };
    assert_eq!(write(true, Ok(Some(7))), (Ok(true), false));
    assert_eq!(write(true, Ok(None)), (Ok(false), true));
    assert_eq!(write(true, Err("no room")), (Err("no room"), true));
    // Nobody listens, so it goes nowhere.
    assert_eq!(write(false, Ok(Some(7))), (Ok(true), true));
}

/// A question of one connection, with Bluetooth keys.
fn question(desk: &Desk, seat: usize) {
    let ask = Ask {
        what: What::ForgetOthers,
        has_bond: true,
        taken: None,
        hello: Bytes::EMPTY,
        welcome: Bytes::EMPTY,
        bytes: Bytes::EMPTY,
    };
    let key = Key::from_bytes(&BOND).unwrap();
    desk.ask(seat, ask, Some(&key));
}

const BOND: [u8; Key::SIZE] = {
    let mut bond = [7; Key::SIZE];
    // The format, and the kind of the address.
    bond[0] = 1;
    bond[1] = 0;
    bond
};

/// The next phone in the same place hears and does nothing that belongs to the one before.
#[test]
fn a_place_at_the_desk_is_empty_for_the_next_connection() {
    let desk = Desk::new();
    let mut bond = [0; Key::SIZE];
    let nobody = &mut Verified::nobody();
    let seat = desk.sit(1).unwrap();

    // The question of the first one is gone with it, and its keys are too.
    question(&desk, seat);
    assert!(desk.has_question());
    desk.leave(seat);
    assert!(!desk.has_question());
    assert!(desk.question(0, &mut bond).is_none());

    // An answer that comes too late goes to nobody.
    assert_eq!(desk.sit(2), Some(seat));
    question(&desk, seat);
    let (_, asks, _) = desk.question(0, &mut bond).unwrap();
    assert_eq!((asks, bond), (2, BOND));
    desk.leave(seat);
    assert_eq!(desk.sit(3), Some(seat));
    desk.answer(seat, asks, Said::Proved.into(), nobody);
    assert!(!desk.has_reply(seat));
    desk.end(seat, asks);
    assert!(!desk.is_ending() && !desk.must_end(seat));

    // Nor does an answer stay that the first one has not taken, or that it had to end.
    desk.answer(seat, 3, Said::Proved.into(), nobody);
    desk.end(seat, 3);
    assert!(desk.has_reply(seat) && desk.is_ending());
    desk.leave(seat);
    assert_eq!(desk.sit(4), Some(seat));
    assert!(!desk.has_reply(seat) && !desk.is_ending());
    assert!(desk.reply(seat, nobody).is_none());

    // There are two places.
    assert_eq!(desk.sit(5), Some(1 - seat));
    assert_eq!(desk.sit(6), None);
}

/// The door has answered, and before the session has its turn, another phone connects.
#[test]
fn a_new_phone_does_not_take_the_wake_up_of_another_one() {
    for ends in [false, true] {
        let desk = Desk::new();
        assert_eq!(desk.sit(1), Some(0));
        let mut context = Context::from_waker(Waker::noop());
        let mut waits = pin!(desk.wait(0));
        assert!(waits.as_mut().poll(&mut context).is_pending());
        match ends {
            true => desk.end(0, 1),
            false => desk.answer(0, 1, Said::Done.into(), &mut Verified::nobody()),
        }
        assert_eq!(desk.sit(2), Some(1));
        assert!(waits.as_mut().poll(&mut context).is_ready(), "{ends}");
    }
    // But the one who sits down later does not get it.
    let desk = Desk::new();
    assert_eq!(desk.sit(1), Some(0));
    desk.end(0, 1);
    desk.leave(0);
    assert_eq!(desk.sit(2), Some(0));
    let mut context = Context::from_waker(Waker::noop());
    assert!(pin!(desk.wait(0)).poll(&mut context).is_pending());
}

/// A phone that asks again and again keeps the other one waiting for one question at most.
#[test]
fn both_places_at_the_desk_have_their_turn() {
    let desk = Desk::new();
    let mut bond = [0; Key::SIZE];
    let mut last = 1;
    desk.sit(1);
    desk.sit(2);
    for turn in 0..6 {
        question(&desk, 0);
        question(&desk, 1);
        let (seat, _, _) = desk.question(last, &mut bond).unwrap();
        assert_eq!(seat, turn % 2);
        last = seat;
    }
    // Alone, each has its turn at once.
    while desk.question(last, &mut bond).is_some() {}
    for seat in [0, 0, 1, 1] {
        question(&desk, seat);
        assert_eq!(desk.question(last, &mut bond).unwrap().0, seat);
        last = seat;
    }
}

/// **Only an optimised build can fail here**, so `scripts/check.sh` runs these tests in one too. Without optimisation, taking
/// something out of an `Option` overwrites all of it.
#[test]
fn the_desk_keeps_no_bluetooth_keys() {
    let desk = Box::new(Desk::new());
    let copies = || {
        let from = (&raw const *desk).cast::<u8>();
        // SAFETY: all inside the desk, and nobody else uses it now.
        let read = |n| unsafe {
            from.add(n)
                .cast::<core::mem::MaybeUninit<u8>>()
                .read_volatile()
        };
        // SAFETY: only compared. A place that was never filled has some number too.
        let bytes: Vec<u8> = (0..size_of::<Desk>())
            .map(|n| unsafe { read(n).assume_init() })
            .collect();
        let is_part = |part: &&[u8]| **part == [0xA7; 32];
        bytes.windows(32).filter(is_part).count()
    };
    let mut bond = [0xA7; Key::SIZE];
    bond[..2].copy_from_slice(&[1, 0]);
    let roles = [Role::User; 4];
    for phones in [4, 1, 0] {
        let keys = std::array::from_fn(|n| (n < phones).then_some(&bond));
        desk.publish(keys, roles);
        assert_eq!(copies() > 0, phones > 0, "the search works");
        let taken = desk.take_keys().unwrap();
        assert_eq!(taken.iter().flatten().count(), phones);
        assert_eq!(copies(), 0, "{phones}");
        assert!(desk.take_keys().is_none());
    }
    // A shorter list that comes before the device has read the longer one.
    desk.publish([Some(&bond); 4], roles);
    desk.publish([None; 4], roles);
    assert_eq!(copies(), 0);
}
