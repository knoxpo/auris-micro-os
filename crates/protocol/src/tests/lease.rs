//! Who may steer, and when that ends.

use auris_protocol::auris::{Given, Reason, Release, Released, Take};
use auris_protocol::{Answer, Connection, End, EndedBy, Leases, Received, Ticket};

use super::fan::{Command, LEASE_LAMP, LEASE_MOTOR, LEASES, SetSpeed};
use super::{bytes, ticket, user};

const LIMIT: u16 = 5_000;

struct Device {
    leases: Leases<2>,
    now: u32,
    number: u16,
}

fn device(now: u32) -> Device {
    Device {
        leases: Leases::new(LEASES, LIMIT),
        now,
        number: 1,
    }
}

impl Device {
    fn take(&mut self, phone: &mut Connection, scope: u8, time: u16) -> Vec<u8> {
        self.number += 1;
        let take = Take { scope, time };
        let ticket = ticket(phone, self.number, &take);
        let answer = self.leases.take(phone, ticket, &take, self.now);
        answer.unwrap().to_vec()
    }

    fn release(&mut self, phone: &mut Connection, scope: u8) -> Vec<u8> {
        self.number += 1;
        let release = Release { scope };
        let ticket = ticket(phone, self.number, &release);
        let answer = self.leases.release(phone, ticket, &release, self.now);
        answer.unwrap().to_vec()
    }

    fn given(&self, scope: u8, time: u16) -> Vec<u8> {
        bytes(self.number, &Given { scope, time })
    }

    fn released(&self, scope: u8) -> Vec<u8> {
        bytes(self.number, &Released { scope })
    }

    fn refused(&self, reason: Reason, wait: u32) -> Vec<u8> {
        Answer::refused(3, self.number, reason.into(), wait).to_vec()
    }

    fn end(&mut self) -> Option<(u8, u32, EndedBy)> {
        let end = self.leases.next_end(self.now);
        end.map(
            |End {
                 scope,
                 connection,
                 by,
             }| (scope, connection, by),
        )
    }

    /// A command that needs the motor, and waits in the program.
    fn queue(&mut self, phone: &mut Connection) -> Ticket {
        self.number += 1;
        let id = phone.id();
        let message = bytes(self.number, &SetSpeed { level: 1 });
        let holds = |scope| self.leases.holds(id, scope, self.now);
        match phone.receive::<Command>(&message, holds) {
            Received::Product(ticket, _) => ticket,
            other => panic!("{other:?}"),
        }
    }

    /// Whether a command that needs the motor gets through.
    fn steers(&mut self, phone: &mut Connection) -> bool {
        self.number += 1;
        let id = phone.id();
        let message = bytes(self.number, &SetSpeed { level: 1 });
        let holds = |scope| self.leases.holds(id, scope, self.now);
        match phone.receive::<Command>(&message, holds) {
            Received::Product(ticket, Command::SetSpeed(_)) => {
                assert!(self.leases.allow(&ticket, self.now));
                assert!(phone.refuse(ticket, Reason::Failed, 0).is_some());
                true
            }
            Received::Answer(answer) => {
                assert_eq!(answer[4], Reason::NeedsLease as u8);
                false
            }
            other => panic!("{other:?}"),
        }
    }
}

/// Times that wrap in the middle of a lease.
const TIMES: [u32; 5] = [0, 1_000_000, u32::MAX - 6_000, u32::MAX - 2_000, u32::MAX];

#[test]
fn a_lease_ends_by_time_and_the_program_hears_of_it_once() {
    for start in TIMES {
        let mut device = device(start);
        let mut phone = user(1);
        assert!(!device.steers(&mut phone));
        assert_eq!(device.leases.wait_ms(start), None);
        let answer = device.take(&mut phone, LEASE_MOTOR, 3_000);
        assert_eq!(answer, device.given(LEASE_MOTOR, 3_000));
        for later in [0, 1, 2_999] {
            device.now = start.wrapping_add(later);
            assert!(device.steers(&mut phone), "after {later}");
            assert_eq!(device.end(), None);
            assert_eq!(device.leases.wait_ms(device.now), Some(3_000 - later));
        }
        device.now = start.wrapping_add(3_000);
        assert!(
            !device.steers(&mut phone),
            "nobody has asked for the end yet"
        );
        assert_eq!(device.leases.wait_ms(device.now), Some(0));
        assert_eq!(device.end(), Some((LEASE_MOTOR, 1, EndedBy::Time)));
        assert_eq!(device.end(), None);
        assert_eq!(device.leases.wait_ms(device.now), None);
    }
}

#[test]
fn a_lease_is_renewed_and_never_longer_than_the_limit() {
    for start in TIMES {
        let mut device = device(start);
        let mut phone = user(1);
        for round in 0..10 {
            device.now = start.wrapping_add(round * 4_999);
            let answer = device.take(&mut phone, LEASE_MOTOR, 60_000);
            assert_eq!(answer, device.given(LEASE_MOTOR, LIMIT));
            assert_eq!(device.end(), None, "round {round}");
        }
        device.now = device.now.wrapping_add(LIMIT.into());
        // Too late to renew: this end is the first thing to do.
        let answer = device.take(&mut phone, LEASE_MOTOR, 1_000);
        assert_eq!(answer, device.refused(Reason::Busy, 100));
        assert_eq!(device.end(), Some((LEASE_MOTOR, 1, EndedBy::Time)));
        let answer = device.take(&mut phone, LEASE_MOTOR, 1_000);
        assert_eq!(answer, device.given(LEASE_MOTOR, 1_000));
        assert_eq!(device.end(), None);
    }
}

#[test]
fn nobody_can_take_a_lease_away() {
    let mut device = device(u32::MAX - 1_000);
    let (mut first, mut second) = (user(1), user(2));
    device.take(&mut first, LEASE_MOTOR, 4_000);
    device.now = device.now.wrapping_add(1_500);
    let answer = device.take(&mut second, LEASE_MOTOR, 1);
    assert_eq!(answer, device.refused(Reason::LeaseTaken, 2_500));
    let answer = device.release(&mut second, LEASE_MOTOR);
    assert_eq!(answer, device.released(LEASE_MOTOR));
    device.leases.end(&second);
    assert_eq!(device.end(), None);
    assert!(device.steers(&mut first) && !device.steers(&mut second));
    // Another scope is free.
    let answer = device.take(&mut second, LEASE_LAMP, 100);
    assert_eq!(answer, device.given(LEASE_LAMP, 100));
    assert!(!device.steers(&mut second));

    // After the time that it was told, it is free.
    device.now = device.now.wrapping_add(2_500);
    assert_eq!(device.end(), Some((LEASE_MOTOR, 1, EndedBy::Time)));
    assert_eq!(device.end(), Some((LEASE_LAMP, 2, EndedBy::Time)));
    device.take(&mut second, LEASE_MOTOR, 100);
    assert!(device.steers(&mut second) && !device.steers(&mut first));
}

#[test]
fn a_release_and_the_same_again_after_a_lost_reply() {
    let mut device = device(5);
    let mut phone = user(1);
    device.take(&mut phone, LEASE_MOTOR, 1_000);
    for _ in 0..2 {
        let answer = device.release(&mut phone, LEASE_MOTOR);
        assert_eq!(answer, device.released(LEASE_MOTOR));
        assert!(!device.steers(&mut phone));
    }
    assert_eq!(device.end(), Some((LEASE_MOTOR, 1, EndedBy::Release)));
    assert_eq!(device.end(), None);
    device.now += 10_000;
    assert_eq!(device.end(), None);
}

#[test]
fn a_lease_ends_with_the_connection() {
    let mut device = device(5);
    let mut phone = user(1);
    device.take(&mut phone, LEASE_MOTOR, 1_000);
    device.take(&mut phone, LEASE_LAMP, 1_000);
    device.leases.end(&phone);
    // It has a new connection before the program has looked.
    let mut again = user(2);
    let answer = device.take(&mut again, LEASE_MOTOR, 1_000);
    assert_eq!(answer, device.refused(Reason::Busy, 100));
    assert!(!device.steers(&mut again));
    assert_eq!(device.end(), Some((LEASE_MOTOR, 1, EndedBy::Connection)));
    assert_eq!(device.end(), Some((LEASE_LAMP, 1, EndedBy::Connection)));
    assert_eq!(device.end(), None);
    device.leases.end(&phone);
    assert_eq!(device.end(), None);
    assert!(!device.steers(&mut again), "it got its lease back");
}

/// A command waits in a queue while its lease ends.
#[test]
fn a_command_that_waited_too_long() {
    let mut device = device(0);
    let mut phone = user(1);
    device.take(&mut phone, LEASE_MOTOR, 1_000);
    let ticket = device.queue(&mut phone);
    assert!(device.leases.allow(&ticket, 999));
    assert!(!device.leases.allow(&ticket, 1_000));
    device.leases.end(&phone);
    assert!(!device.leases.allow(&ticket, 999));
    // One without a lease may always be done.
    let rename = super::fan::Rename { title: "" };
    let message = bytes(91, &rename);
    let received = phone.receive::<Command>(&message, |_| None);
    let Received::Product(ticket, _) = received else {
        panic!("not taken");
    };
    assert!(device.leases.allow(&ticket, 1_000));
}

/// The program has made the output safe. An old command must not switch it on again.
#[test]
fn a_new_lease_does_not_bring_back_an_old_command() {
    for start in TIMES {
        for by in [EndedBy::Release, EndedBy::Time] {
            let mut device = device(start);
            let mut phone = user(1);
            device.take(&mut phone, LEASE_MOTOR, 1_000);
            let old = device.queue(&mut phone);
            // It is still the same lease after it was renewed.
            device.now = start.wrapping_add(900);
            device.take(&mut phone, LEASE_MOTOR, 1_000);
            assert!(device.leases.allow(&old, device.now));

            if by == EndedBy::Release {
                device.release(&mut phone, LEASE_MOTOR);
            } else {
                device.now = device.now.wrapping_add(1_000);
            }
            assert!(!device.leases.allow(&old, device.now));
            assert_eq!(device.end(), Some((LEASE_MOTOR, 1, by)));
            // Another lease in between changes nothing.
            device.take(&mut phone, LEASE_LAMP, 1_000);
            let answer = device.take(&mut phone, LEASE_MOTOR, 1_000);
            assert_eq!(answer, device.given(LEASE_MOTOR, 1_000));
            assert!(!device.leases.allow(&old, device.now), "{by:?}");
            let new = device.queue(&mut phone);
            assert!(device.leases.allow(&new, device.now));
        }
    }
}

/// Two tasks read the clock, and the one that read it first gets to the leases last.
#[test]
fn a_time_that_is_a_little_older_ends_nothing() {
    for start in TIMES {
        for older in [1, 5_000, 65_535] {
            let mut device = device(start);
            let (mut first, mut second) = (user(1), user(2));
            device.take(&mut first, LEASE_MOTOR, 1_000);
            device.now = start.wrapping_sub(older);
            assert_eq!(device.end(), None, "{older} ms");
            assert_eq!(device.leases.wait_ms(device.now), Some(1_000));
            assert!(device.steers(&mut first));
            let answer = device.take(&mut second, LEASE_MOTOR, 1_000);
            assert_eq!(answer, device.refused(Reason::LeaseTaken, 1_000));
            // It still ends at its time.
            device.now = start.wrapping_add(1_000);
            assert_eq!(device.end(), Some((LEASE_MOTOR, 1, EndedBy::Time)));
        }
        // A time far away is a later one, so a lease that nobody looked at is over.
        for later in [1_000, 1 << 31, u32::MAX - 65_535] {
            let mut device = device(start);
            let mut phone = user(1);
            device.take(&mut phone, LEASE_MOTOR, 1_000);
            device.now = start.wrapping_add(later);
            assert_eq!(device.end(), Some((LEASE_MOTOR, 1, EndedBy::Time)));
        }
    }
}

/// How it is now. The owner of the project still has to decide whether it stays like this.
#[test]
fn a_phone_that_renews_in_time_keeps_its_lease() {
    let mut device = device(0);
    let (mut first, mut second) = (user(1), user(2));
    for _ in 0..720 {
        let answer = device.take(&mut first, LEASE_MOTOR, LIMIT);
        assert_eq!(answer, device.given(LEASE_MOTOR, LIMIT));
        let answer = device.take(&mut second, LEASE_MOTOR, LIMIT);
        assert_eq!(answer, device.refused(Reason::LeaseTaken, LIMIT.into()));
        device.now += u32::from(LIMIT) / 2;
        assert_eq!(device.end(), None);
    }
}

#[test]
fn a_scope_or_a_time_that_does_not_exist() {
    let mut device = device(0);
    let mut phone = user(1);
    for (scope, time) in [(2, 1_000), (0, 1_000), (LEASE_MOTOR, 0)] {
        let answer = device.take(&mut phone, scope, time);
        assert_eq!(answer, device.refused(Reason::OutOfRange, 0));
    }
    let answer = device.release(&mut phone, 2);
    assert_eq!(answer, device.refused(Reason::OutOfRange, 0));
    assert_eq!(device.end(), None);
}
