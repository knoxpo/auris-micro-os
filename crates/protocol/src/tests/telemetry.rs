//! The queue of telemetry.

use auris_protocol::auris::Role;
use auris_protocol::{Connection, HEADER, Reader, Reading, Verified, Why, limits};

use super::fan::{Current, Noise, Readings};
use super::{stranger, user};

fn publish(readings: &mut Readings, at_ms: u32, current: u16) {
    readings.publish(at_ms, &Current { current }).unwrap();
}

fn next(readings: &mut Readings, phone: &Connection) -> Option<Reading<Current>> {
    let mut out = [0; 64];
    let message = readings.next(phone, &mut out).unwrap()?;
    assert_eq!(message[..HEADER], [0x42, 129, 0, 0]);
    Some(Reader::new(&message[HEADER..]).value().unwrap())
}

fn counts(readings: &mut Readings, phone: &Connection) -> Vec<u16> {
    let all = std::iter::from_fn(|| next(readings, phone));
    all.map(|reading| reading.count).collect()
}

#[test]
fn the_oldest_goes_and_the_count_shows_it() {
    let mut readings = Readings::new();
    publish(&mut readings, 0, 0);
    let (fast, slow) = (user(1), user(2));
    // Nothing from before it asked.
    assert_eq!(next(&mut readings, &fast), None);
    assert_eq!(next(&mut readings, &slow), None);
    for at in 1..=20 {
        publish(&mut readings, at * 10, at as u16 + 100);
        let reading = next(&mut readings, &fast).unwrap();
        let at = at as u16;
        assert_eq!((reading.count, reading.values.current), (at, at + 100));
        assert_eq!(reading.at_ms, u32::from(at) * 10);
        assert_eq!(next(&mut readings, &fast), None);
    }
    assert_eq!(limits::READINGS, 8);
    let kept: Vec<_> = (13..=20).collect();
    assert_eq!(counts(&mut readings, &slow), kept);
}

#[test]
fn the_count_and_the_time_wrap() {
    let mut readings = Readings::new();
    let (phone, stalled) = (user(1), user(2));
    assert_eq!(next(&mut readings, &phone), None);
    assert_eq!(next(&mut readings, &stalled), None);
    let mut now = u32::MAX - 1_000;
    for at in 0..=70_000_u32 {
        publish(&mut readings, now, 0);
        let reading = next(&mut readings, &phone).unwrap();
        assert_eq!((reading.count, reading.at_ms), (at as u16, now));
        now = now.wrapping_add(700);
    }
    // More than 65,536 were dropped here, and still it gets exactly the last ones.
    let kept: Vec<_> = (69_993..=70_000_u32).map(|at| at as u16).collect();
    assert_eq!(counts(&mut readings, &stalled), kept);
}

#[test]
fn old_readings_do_not_come_again_after_a_break() {
    let mut readings = Readings::new();
    let phones = [user(1), user(2)];
    for phone in &phones {
        assert_eq!(next(&mut readings, phone), None);
    }
    for at in 0..5 {
        publish(&mut readings, at, 0);
    }
    // There is no place for a third one.
    let again = user(3);
    assert_eq!(next(&mut readings, &again), None);
    publish(&mut readings, 5, 0);
    assert_eq!(next(&mut readings, &again), None);
    readings.end(&phones[0]);
    assert_eq!(next(&mut readings, &again), None);
    publish(&mut readings, 6, 0);
    assert_eq!(counts(&mut readings, &again), [6]);
    assert_eq!(counts(&mut readings, &phones[1]).len(), 7);
}

#[test]
fn only_a_phone_with_a_role_gets_telemetry() {
    let mut readings = Readings::new();
    let proved = user(1);
    let mut other = stranger(2, [1, 0]);
    let mut version = stranger(3, [2, 0]);
    version.verify(Verified::without_proof_in_a_test(Role::Owner));
    for phone in [&proved, &other, &version] {
        assert_eq!(next(&mut readings, phone), None);
    }
    publish(&mut readings, 1, 1);
    assert_eq!(next(&mut readings, &other), None);
    assert_eq!(next(&mut readings, &version), None);
    assert_eq!(counts(&mut readings, &proved), [0]);
    // It took no place, and begins with its proof.
    other.verify(Verified::without_proof_in_a_test(Role::User));
    assert_eq!(next(&mut readings, &other), None);
    publish(&mut readings, 1, 1);
    assert_eq!(counts(&mut readings, &other), [1]);
}

#[test]
fn readings_of_two_kinds_and_one_that_does_not_fit() {
    let mut readings = Readings::new();
    let phone = user(1);
    let mut out = [0; 64];
    assert_eq!(readings.next(&phone, &mut out), Ok(None));
    let levels = [1, 2, 3, 4];
    readings.publish(0x0102, &Noise { levels }).unwrap();
    publish(&mut readings, 3, 0x0405);
    // This one is lost, and the next one is not.
    let small = &mut [0; 12];
    assert_eq!(readings.next(&phone, small), Err(Why::TooLarge));
    let message = readings.next(&phone, small).unwrap().unwrap();
    assert_eq!(message, [0x42, 129, 0, 0, 1, 0, 3, 0, 0, 0, 5, 4]);
    readings.publish(0x0102, &Noise { levels }).unwrap();
    let message = readings.next(&phone, &mut out).unwrap().unwrap();
    let expected = [0x42, 130, 0, 0, 2, 0, 2, 1, 0, 0, 1, 2, 3, 4];
    assert_eq!(message, expected);
}
