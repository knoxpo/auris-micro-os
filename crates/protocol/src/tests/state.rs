//! Sync, one message after the other.

use std::num::NonZeroU32;

use auris_protocol::auris::{Reason, Role, Sync, Synced};
use auris_protocol::{Answer, Connection, Header, Reader, Verified, Why};

use super::app::App;
use super::fan::{Air, Blocked, Hours, Speed, State, Title};
use super::{bytes, stranger, ticket, user};

const START: u32 = 0xE491_3A5C;

fn speed(level: u8) -> Speed {
    Speed { level }
}

fn hours(hours: u32) -> Hours {
    Hours { hours }
}

/// A device with a value in every record, at revision 5.
fn device() -> State {
    let mut state = State::new(START);
    fill(&mut state);
    state
}

fn fill(state: &mut State) {
    state.set(&speed(10)).unwrap();
    state.set(&Title { title: "fan" }).unwrap();
    state.set(&hours(7)).unwrap();
    state.set(&Blocked).unwrap();
    let (inside, outside) = (210, -35);
    state.set(&Air { inside, outside }).unwrap();
}

/// What the device sent, for reading in a test.
#[derive(Debug, PartialEq)]
enum Sent {
    /// ID and revision.
    Record(u8, u32),
    Synced(u32, u32),
}
use Sent::{Record, Synced as Done};

/// Moves one message to the app.
fn one(state: &mut State, phone: &mut Connection, app: &mut App) -> Option<Sent> {
    let mut out = [0; 512];
    let message = state.next(phone, &mut out).unwrap()?;
    let (header, fields) = Header::split(message).unwrap();
    if (header.group, header.kind) == (2, 129) {
        let synced: Synced = Reader::new(fields).value().unwrap();
        app.synced(&synced);
        return Some(Done(synced.start, synced.revision));
    }
    assert_eq!((header.group, header.number), (0x41, 0));
    app.record(header.kind - 128, fields);
    let revision = u32::from_le_bytes(fields[..4].try_into().unwrap());
    Some(Record(header.kind - 128, revision))
}

fn all(state: &mut State, phone: &mut Connection, app: &mut App) -> Vec<Sent> {
    std::iter::from_fn(|| one(state, phone, app)).collect()
}

fn ask(state: &mut State, phone: &mut Connection, number: u16, known: Sync) -> Option<Answer> {
    let ticket = ticket(phone, number, &known);
    state.sync(phone, ticket, &known)
}

fn begin(state: &mut State, phone: &mut Connection, app: &mut App) {
    assert_eq!(ask(state, phone, 2, app.sync()), None);
}

/// A new phone that has everything.
fn synced(state: &mut State, id: u32) -> (Connection, App) {
    let (mut phone, mut app) = (user(id), App::default());
    begin(state, &mut phone, &mut app);
    all(state, &mut phone, &mut app);
    assert!(app.current);
    (phone, app)
}

#[test]
fn a_new_phone_gets_everything_and_then_only_changes() {
    let mut state = device();
    let (mut phone, mut app) = (user(1), App::default());
    assert_eq!(state.next(&mut phone, &mut [0; 512]), Ok(None), "no Sync");
    begin(&mut state, &mut phone, &mut app);
    assert_eq!(
        all(&mut state, &mut phone, &mut app),
        [
            Record(1, 1),
            Record(2, 2),
            Record(5, 3),
            Record(6, 4),
            Record(7, 5),
            Done(START, 5)
        ]
    );
    state.set(&hours(8)).unwrap();
    assert_eq!(all(&mut state, &mut phone, &mut app), [Record(5, 6)]);
    assert_eq!(app.records[&5], [8, 0, 0, 0]);
    assert_eq!(app.records[&2], b"\x03fan");
    assert_eq!(app.known(), (START, 6));

    // The same value is no change.
    state.set(&hours(8)).unwrap();
    state.set(&Blocked).unwrap();
    assert_eq!(all(&mut state, &mut phone, &mut app), []);
    assert_eq!(state.at(), (START, 6));

    // It comes back.
    state.end(&phone);
    state.set(&speed(11)).unwrap();
    state.set(&hours(9)).unwrap();
    state.set(&speed(12)).unwrap();
    let mut phone = user(2);
    begin(&mut state, &mut phone, &mut app);
    let sent = all(&mut state, &mut phone, &mut app);
    assert_eq!(sent, [Record(5, 8), Record(1, 9), Done(START, 9)]);
    assert_eq!(app.records[&1], [12]);
}

#[test]
fn nothing_changed() {
    let mut state = device();
    let (phone, mut app) = synced(&mut state, 1);
    state.end(&phone);
    let mut phone = user(2);
    begin(&mut state, &mut phone, &mut app);
    let sent = all(&mut state, &mut phone, &mut app);
    assert_eq!(sent, [Done(START, 5)]);
}

/// The lowest revision goes first, so whatever comes before a break counts, and nothing is left out.
#[test]
fn a_break_after_every_message() {
    for breaks in 0..20 {
        let mut state = device();
        let (other, mut others) = synced(&mut state, 1);
        let mut other = other;
        let (phone, mut app) = synced(&mut state, 2);
        state.end(&phone);
        state.set(&hours(100)).unwrap();
        state.set(&speed(50)).unwrap();
        // The same break twice, in a sync and in the changes after it.
        for (id, more) in [(3, 1), (4, 2)] {
            let mut phone = user(id);
            begin(&mut state, &mut phone, &mut app);
            for at in 0..breaks {
                // Changes in the middle.
                match at {
                    1 => state.set(&speed(60 + more)).unwrap(),
                    2 => state.set(&hours(200 + u32::from(more))).unwrap(),
                    3 => state.set(&Title { title: "later" }).unwrap(),
                    _ => {}
                }
                one(&mut state, &mut phone, &mut app);
            }
            app.lost();
            state.end(&phone);
        }
        state.set(&speed(99)).unwrap();
        let mut phone = user(5);
        begin(&mut state, &mut phone, &mut app);
        all(&mut state, &mut phone, &mut app);
        all(&mut state, &mut other, &mut others);
        assert_eq!(app.records, others.records, "after {breaks} messages");
        assert_eq!(app.records.len(), 5);
        assert_eq!(app.records[&1], [99]);
    }
}

#[test]
fn after_a_restart_everything_comes_again() {
    let mut state = device();
    let (_, mut app) = synced(&mut state, 1);
    // It has not set all of its records this time.
    let mut state = State::new(START ^ 1);
    state.set(&speed(3)).unwrap();
    let mut phone = user(2);
    begin(&mut state, &mut phone, &mut app);
    let sent = all(&mut state, &mut phone, &mut app);
    assert_eq!(sent, [Record(1, 1), Done(START ^ 1, 1)]);
    assert_eq!(
        app.records.len(),
        1,
        "the app kept what the device no longer has"
    );
}

#[test]
fn a_revision_that_we_never_had() {
    let mut state = device();
    for (start, revision, records) in [
        (START, 5, 0),
        (START, 6, 5),
        (START, u32::MAX, 5),
        (START, 0, 5),
        (START, 3, 2),
        (0, 0, 5),
        (START + 1, 5, 5),
    ] {
        let mut phone = user(1);
        assert_eq!(
            ask(&mut state, &mut phone, 2, Sync { start, revision }),
            None
        );
        let sent = all(&mut state, &mut phone, &mut App::default());
        assert_eq!(sent.len(), records + 1, "{start} {revision}");
        assert_eq!(sent.last(), Some(&Done(START, 5)));
    }
}

/// Each time before the phone can take a message, two records change. With a plain "lowest revision
/// first", the second one would never be sent.
#[test]
fn a_slow_phone_gets_every_record() {
    let mut state = device();
    let (mut phone, mut app) = synced(&mut state, 1);
    let change = |state: &mut State, at: u32| {
        state.set(&hours(1000 + at)).unwrap();
        state.set(&speed(at as u8)).unwrap();
    };
    for at in 0..100 {
        change(&mut state, at);
        one(&mut state, &mut phone, &mut app).unwrap();
        let hours = u32::from_le_bytes(app.records[&5][..].try_into().unwrap());
        let new = 1000 + at - hours <= 1 && (at == 0 || at as u8 - app.records[&1][0] <= 1);
        assert!(new, "{at}: {:?}", app.records);
    }
    // Two are left, and not two hundred.
    assert!(all(&mut state, &mut phone, &mut app).len() <= 2);

    // The same during a sync, which still ends.
    let (mut phone, mut app) = (user(2), App::default());
    begin(&mut state, &mut phone, &mut app);
    let mut count = 0;
    while !app.current && count < 20 {
        change(&mut state, 100 + count);
        one(&mut state, &mut phone, &mut app).unwrap();
        count += 1;
    }
    assert_eq!((count, app.records.len()), (6, 5));
}

/// What a phone has got is right up to its number, also if a record was newer than its number said.
#[test]
fn a_record_that_changes_while_it_waits_keeps_its_place() {
    let mut state = device();
    let (mut phone, mut app) = synced(&mut state, 1);
    state.set(&speed(1)).unwrap();
    state.set(&hours(1)).unwrap();
    state.set(&speed(2)).unwrap();
    let sent = one(&mut state, &mut phone, &mut app);
    assert_eq!((sent, app.records[&1][0]), (Some(Record(1, 6)), 2));
    // The break is before the hours.
    state.end(&phone);
    let mut phone = user(2);
    begin(&mut state, &mut phone, &mut app);
    let sent = all(&mut state, &mut phone, &mut app);
    assert_eq!(sent, [Record(5, 7), Record(1, 8), Done(START, 8)]);
}

#[test]
fn each_phone_has_its_own_progress() {
    let mut state = device();
    let (mut fast, mut at_once) = synced(&mut state, 1);
    let (mut slow, mut late) = (user(2), App::default());
    begin(&mut state, &mut slow, &mut late);
    for level in 20..30 {
        state.set(&speed(level)).unwrap();
        let sent = all(&mut state, &mut fast, &mut at_once);
        assert_eq!(sent, [Record(1, u32::from(level) - 14)]);
    }
    one(&mut state, &mut slow, &mut late);
    assert_eq!(late.records[&1], [29]);
    all(&mut state, &mut slow, &mut late);
    assert_eq!(late.records, at_once.records);

    // There is no place for a third one until another has gone.
    let mut third = user(3);
    let known = Sync {
        start: 0,
        revision: 0,
    };
    let busy = Answer::refused(2, 2, Reason::Busy.into(), 100);
    assert_eq!(ask(&mut state, &mut third, 2, known), Some(busy));
    assert_eq!(state.next(&mut third, &mut [0; 512]), Ok(None));
    state.end(&fast);
    assert_eq!(ask(&mut state, &mut third, 3, known), None);
    // The end of a phone is not that of the other.
    state.set(&speed(77)).unwrap();
    assert_eq!(all(&mut state, &mut slow, &mut late).len(), 1);
}

#[test]
fn a_second_sync_takes_the_place_of_the_first() {
    let mut state = device();
    let (mut phone, mut app) = (user(1), App::default());
    begin(&mut state, &mut phone, &mut app);
    one(&mut state, &mut phone, &mut app);
    let refused = Answer::refused(2, 2, Reason::NotNow.into(), 0);
    let known = app.sync();
    assert_eq!(ask(&mut state, &mut phone, 3, known), Some(refused));
    assert_eq!(all(&mut state, &mut phone, &mut app).len(), 6);
    // Both have an answer, so the phone has room for four requests again.
    for number in 4..8 {
        let known = app.sync();
        ask(&mut state, &mut phone, number, known);
    }
    all(&mut state, &mut phone, &mut app);
    assert!(app.current);
}

/// It would take 497 days with 100 changes each second.
#[test]
fn a_full_counter_is_like_a_restart() {
    let last = u32::MAX - 5;
    let mut state = State::with_revision(START, last);
    fill(&mut state);
    let (phone, mut away) = synced(&mut state, 1);
    assert_eq!(away.known(), (START, u32::MAX));
    state.end(&phone);
    let (mut here, mut app) = synced(&mut state, 2);
    // This one is in the middle of a sync.
    let (mut slow, mut late) = (user(3), App::default());
    begin(&mut state, &mut slow, &mut late);
    one(&mut state, &mut slow, &mut late);

    state.set(&speed(11)).unwrap();
    assert_eq!(state.at(), (START + 1, 6));
    assert_eq!(all(&mut state, &mut here, &mut app).len(), 5);
    // The sync still ends, also with a change before each message.
    for at in 0..6 {
        assert!(!late.current);
        state.set(&hours(at)).unwrap();
        one(&mut state, &mut slow, &mut late);
    }
    assert_eq!((late.current, late.known().0), (true, START + 1));
    all(&mut state, &mut slow, &mut late);
    all(&mut state, &mut here, &mut app);
    assert_eq!(late.records, app.records);
    // Whoever comes back gets everything, connected or not at that time.
    state.end(&here);
    state.end(&slow);
    for (id, app) in [(4, &mut app), (5, &mut away)] {
        let mut phone = user(id);
        begin(&mut state, &mut phone, app);
        assert_eq!(all(&mut state, &mut phone, app).len(), 6);
        assert_eq!(app.records, late.records);
        assert_eq!(app.known(), state.at());
    }
}

#[test]
fn a_phone_without_a_proof_or_version_gets_no_state() {
    let mut state = device();
    let mut unproved = stranger(1, [1, 0]);
    let known = Sync {
        start: 0,
        revision: 0,
    };
    let message = bytes(2, &known);
    let received = unproved.receive::<super::fan::Command>(&message, |_| Some(NonZeroU32::MIN));
    let refused = Answer::refused(2, 2, Reason::NotProved.into(), 0);
    assert_eq!(received, auris_protocol::Received::Answer(refused));
    assert_eq!(state.next(&mut unproved, &mut [0; 512]), Ok(None));

    // It has proved itself, but its app cannot read the records of this device.
    let mut other = stranger(2, [2, 0]);
    other.verify(Verified::without_proof_in_a_test(Role::Owner));
    let refused = Answer::refused(2, 2, Reason::Version.into(), 0);
    assert_eq!(ask(&mut state, &mut other, 2, known), Some(refused));
    assert_eq!(state.next(&mut other, &mut [0; 512]), Ok(None));
}

#[test]
fn what_cannot_be_written_is_not_lost() {
    let mut state = device();
    let long = "a".repeat(41);
    assert_eq!(state.set(&Title { title: &long }), Err(Why::Limit));
    assert_eq!(state.at(), (START, 5));
    let (mut phone, mut app) = (user(1), App::default());
    begin(&mut state, &mut phone, &mut app);
    for _ in 0..6 {
        for _ in 0..2 {
            assert_eq!(state.next(&mut phone, &mut [0; 6]), Err(Why::TooLarge));
        }
        one(&mut state, &mut phone, &mut app);
    }
    assert!(app.current);
    assert_eq!(app.records[&2], b"\x03fan");
}
