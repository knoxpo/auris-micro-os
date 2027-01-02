//! Who may steer, and when that ends.

use auris_protocol::auris::{Given, Hello, Reason, Release, Released, Role, Take};
use auris_protocol::limits::LEASE_MS;
use auris_protocol::{
    Answer, Connection, End, EndedBy, Leases, Message, Reader, Received, Requests, Rule, Ticket,
    Wrong,
};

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
        // Some tests ask more often than there are numbers.
        self.number = self.number % 60_000 + 1;
        let take = Take { scope, time };
        let ticket = ticket(phone, self.number, &take);
        let answer = self.leases.take(phone, ticket, &take, self.now);
        answer.unwrap().to_vec()
    }

    fn release(&mut self, phone: &mut Connection, scope: u8) -> Vec<u8> {
        self.number = self.number % 60_000 + 1;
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

#[test]
fn a_phone_that_nobody_waits_for_keeps_its_lease() {
    let mut device = device(0);
    let mut first = user(1);
    for _ in 0..720 {
        let answer = device.take(&mut first, LEASE_MOTOR, LIMIT);
        assert_eq!(answer, device.given(LEASE_MOTOR, LIMIT));
        device.now += u32::from(LIMIT) / 2;
        assert_eq!(device.end(), None);
    }
}

/// The first phone holds the motor for 4 seconds, and after 1 second the second one asks for it.
fn asked_for(start: u32) -> (Device, Connection, Connection) {
    let mut device = device(start);
    let (mut first, mut second) = (user(1), user(2));
    device.take(&mut first, LEASE_MOTOR, 4_000);
    device.now = start.wrapping_add(1_000);
    let answer = device.take(&mut second, LEASE_MOTOR, 1_000);
    assert_eq!(answer, device.refused(Reason::LeaseTaken, 3_000));
    (device, first, second)
}

#[test]
fn once_another_phone_has_asked_the_lease_ends_at_its_time() {
    for start in TIMES {
        let (mut device, mut first, mut second) = asked_for(start);
        for (later, left) in [(1_000, 3_000), (3_000, 1_000), (3_999, 1)] {
            device.now = start.wrapping_add(later);
            // The holder is told how long it still has. It keeps the lease for that time, and no longer.
            for time in [1, 4_000, u16::MAX] {
                let answer = device.take(&mut first, LEASE_MOTOR, time);
                assert_eq!(answer, device.refused(Reason::LeaseTaken, left));
            }
            assert!(device.steers(&mut first) && !device.steers(&mut second));
            assert_eq!(device.leases.wait_ms(device.now), Some(left));
        }
        device.now = start.wrapping_add(4_000);
        // The output goes off first.
        for phone in [&mut first, &mut second] {
            let answer = device.take(phone, LEASE_MOTOR, 1_000);
            assert_eq!(answer, device.refused(Reason::Busy, 100));
        }
        assert_eq!(device.end(), Some((LEASE_MOTOR, 1, EndedBy::Time)));
        // The phone that had it is faster, and does not get it.
        let answer = device.take(&mut first, LEASE_MOTOR, 1_000);
        assert_eq!(answer, device.refused(Reason::LeaseTaken, 2_000));
        assert_eq!(device.leases.wait_ms(device.now), None);
        let answer = device.take(&mut second, LEASE_MOTOR, 1_000);
        assert_eq!(answer, device.given(LEASE_MOTOR, 1_000));
        assert!(device.steers(&mut second) && !device.steers(&mut first));
        // The first one has not asked since then, so the second one may renew.
        let answer = device.take(&mut second, LEASE_MOTOR, 1_000);
        assert_eq!(answer, device.given(LEASE_MOTOR, 1_000));
    }
}

#[test]
fn a_phone_that_does_not_ask_again_loses_its_turn() {
    for start in TIMES {
        // The turn lasts 2 seconds after the wait that the phone was told, or after the program heard of the
        // end, if that was later.
        for heard in [4_000, 4_700, 9_000, 100_000, 1 << 31] {
            for by_the_first in [true, false] {
                let (mut device, mut first, mut second) = asked_for(start);
                device.now = start.wrapping_add(heard);
                assert_eq!(device.end(), Some((LEASE_MOTOR, 1, EndedBy::Time)));
                device.now = start.wrapping_add(heard + 1_999);
                let answer = device.take(&mut first, LEASE_MOTOR, 1_000);
                assert_eq!(answer, device.refused(Reason::LeaseTaken, 1));
                if by_the_first {
                    device.now = device.now.wrapping_add(1);
                    let answer = device.take(&mut first, LEASE_MOTOR, 1_000);
                    assert_eq!(answer, device.given(LEASE_MOTOR, 1_000));
                    // The old request does not count for the new lease.
                    let answer = device.take(&mut first, LEASE_MOTOR, 1_000);
                    assert_eq!(answer, device.given(LEASE_MOTOR, 1_000));
                } else {
                    let answer = device.take(&mut second, LEASE_MOTOR, 1_000);
                    assert_eq!(answer, device.given(LEASE_MOTOR, 1_000));
                }
            }
        }
    }
}

/// The second phone was told to wait until 4,000, and cannot know that it could come earlier.
#[test]
fn a_turn_lasts_as_told_if_the_lease_ends_early() {
    for start in TIMES {
        for by in [EndedBy::Release, EndedBy::Connection] {
            let (mut device, mut first, mut second) = asked_for(start);
            if by == EndedBy::Release {
                device.release(&mut first, LEASE_MOTOR);
            } else {
                device.leases.end(&first);
                first = user(3);
            }
            assert_eq!(device.end(), Some((LEASE_MOTOR, 1, by)));
            for later in [1_000, 3_999, 5_999] {
                device.now = start.wrapping_add(later);
                let answer = device.take(&mut first, LEASE_MOTOR, 1_000);
                let left = 6_000 - later;
                assert_eq!(answer, device.refused(Reason::LeaseTaken, left));
            }
            let answer = device.take(&mut second, LEASE_MOTOR, 1_000);
            assert_eq!(answer, device.given(LEASE_MOTOR, 1_000));
        }
    }
}

#[test]
fn a_phone_that_goes_away_or_gives_up_no_longer_counts() {
    for start in TIMES {
        for goes in [true, false] {
            let (mut device, mut first, mut second) = asked_for(start);
            let mut leave = |device: &mut Device| {
                if goes {
                    device.leases.end(&second);
                } else {
                    // Twice, because the reply can be lost.
                    for _ in 0..2 {
                        let answer = device.release(&mut second, LEASE_MOTOR);
                        assert_eq!(answer, device.released(LEASE_MOTOR));
                    }
                }
            };
            // While the first one holds it, it can renew again.
            leave(&mut device);
            let answer = device.take(&mut first, LEASE_MOTOR, 4_000);
            assert_eq!(answer, device.given(LEASE_MOTOR, 4_000));

            // The same in the time after the end.
            let mut third = user(3);
            device.take(&mut third, LEASE_MOTOR, 1);
            device.leases.end(&first);
            assert_eq!(device.end(), Some((LEASE_MOTOR, 1, EndedBy::Connection)));
            let mut again = user(4);
            let answer = device.take(&mut again, LEASE_MOTOR, 1);
            assert_eq!(answer, device.refused(Reason::LeaseTaken, 6_000));
            device.leases.end(&third);
            let answer = device.take(&mut again, LEASE_MOTOR, 1);
            assert_eq!(answer, device.given(LEASE_MOTOR, 1));
        }
    }
}

#[test]
fn the_same_phone_asks_twice() {
    for start in TIMES {
        let (mut device, mut first, mut second) = asked_for(start);
        for later in [1_000, 2_500, 3_999] {
            device.now = start.wrapping_add(later);
            let answer = device.take(&mut second, LEASE_MOTOR, 60_000);
            assert_eq!(answer, device.refused(Reason::LeaseTaken, 4_000 - later));
        }
        device.release(&mut first, LEASE_MOTOR);
        assert_eq!(device.end(), Some((LEASE_MOTOR, 1, EndedBy::Release)));
        // Asking again has not made its turn longer.
        device.now = start.wrapping_add(5_999);
        let answer = device.take(&mut first, LEASE_MOTOR, 1);
        assert_eq!(answer, device.refused(Reason::LeaseTaken, 1));
        // It gets one lease for its two requests. After that, it needs a new one.
        let answer = device.take(&mut second, LEASE_MOTOR, 1);
        assert_eq!(answer, device.given(LEASE_MOTOR, 1));
        device.now = start.wrapping_add(6_000);
        assert_eq!(device.end(), Some((LEASE_MOTOR, 2, EndedBy::Time)));
        let answer = device.take(&mut first, LEASE_MOTOR, 1);
        assert_eq!(answer, device.given(LEASE_MOTOR, 1));
    }
}

#[test]
fn each_lease_has_its_own_turn() {
    let (mut device, mut first, mut second) = asked_for(0);
    let answer = device.take(&mut second, LEASE_LAMP, 3_000);
    assert_eq!(answer, device.given(LEASE_LAMP, 3_000));
    // Nobody has asked for the lamp, so its holder can renew it.
    let answer = device.take(&mut second, LEASE_LAMP, 3_500);
    assert_eq!(answer, device.given(LEASE_LAMP, 3_500));
    let answer = device.take(&mut first, LEASE_LAMP, 1);
    assert_eq!(answer, device.refused(Reason::LeaseTaken, 3_500));
    // Now each waits for the other. Both leases end at their time.
    for (phone, scope, left) in [
        (&mut first, LEASE_MOTOR, 3_000),
        (&mut second, LEASE_LAMP, 3_500),
    ] {
        let answer = device.take(phone, scope, LIMIT);
        assert_eq!(answer, device.refused(Reason::LeaseTaken, left));
    }
    // To give up one turn does not touch the other scope.
    device.release(&mut second, LEASE_MOTOR);
    let answer = device.take(&mut first, LEASE_MOTOR, 1_000);
    assert_eq!(answer, device.given(LEASE_MOTOR, 1_000));
    let answer = device.take(&mut second, LEASE_LAMP, LIMIT);
    assert_eq!(answer, device.refused(Reason::LeaseTaken, 3_500));
    // A connection that ends takes its lease and its turn along.
    device.leases.end(&first);
    assert_eq!(device.end(), Some((LEASE_MOTOR, 1, EndedBy::Connection)));
    let answer = device.take(&mut second, LEASE_LAMP, LIMIT);
    assert_eq!(answer, device.given(LEASE_LAMP, LIMIT));
}

/// Neither a request that is refused for another reason, nor one over an earlier connection.
#[test]
fn only_a_request_that_could_get_the_lease_counts() {
    let mut device = device(0);
    let mut first = user(1);
    device.take(&mut first, LEASE_MOTOR, 4_000);
    let still_renews = |device: &mut Device, first: &mut Connection| {
        let answer = device.take(first, LEASE_MOTOR, 4_000);
        assert_eq!(answer, device.given(LEASE_MOTOR, 4_000));
    };
    let mut second = user(2);
    let answer = device.take(&mut second, LEASE_MOTOR, 0);
    assert_eq!(answer, device.refused(Reason::OutOfRange, 0));
    still_renews(&mut device, &mut first);

    // The request came, and then the phone had a new connection.
    let (scope, time) = (LEASE_MOTOR, 1_000);
    let take = Take { scope, time };
    let old = ticket(&mut second, 90, &take);
    device.leases.end(&second);
    let mut again = user(3);
    let answer = device.leases.take(&mut again, old, &take, device.now);
    assert_eq!(answer, None);
    still_renews(&mut device, &mut first);
}

/// Who cannot use a lease cannot keep it from others either. Such a phone never gets a ticket.
#[test]
fn take_needs_a_proof_the_version_and_a_role_that_can_use_the_lease() {
    use super::everything::{self, LEASE_HORN, LEASE_MOTOR};
    let phone = |schema: [u8; 2], role: Role| {
        let mut phone = Connection::new(7, everything::VERSION, Role::Owner);
        let hello = Hello {
            protocol: [1, 0],
            schema,
            largest: 512,
        };
        let hello = bytes(1, &hello);
        let _ = phone.receive::<everything::Command>(&hello, |_| None);
        if role != Role::None {
            phone.verify_without_proof_in_a_test(role);
        }
        phone
    };
    let same = everything::VERSION;
    let other = [same[0] + 1, 0];
    // In this schema only an owner has a command for the motor, and a user has one for the horn. No command
    // needs 77, and `Leases` answers that.
    let (none, user, owner) = (Role::None, Role::User, Role::Owner);
    for (schema, role, scope, reason) in [
        (same, none, LEASE_HORN, Some(Reason::NotProved)),
        (same, none, LEASE_MOTOR, Some(Reason::NotProved)),
        (same, user, LEASE_HORN, None),
        (same, user, LEASE_MOTOR, Some(Reason::NotAllowed)),
        (same, user, 77, None),
        (same, owner, LEASE_HORN, None),
        (same, owner, LEASE_MOTOR, None),
        (other, user, LEASE_HORN, Some(Reason::Version)),
        (other, owner, LEASE_MOTOR, Some(Reason::Version)),
    ] {
        let mut phone = phone(schema, role);
        let take = bytes(2, &Take { scope, time: 1_000 });
        match (
            phone.receive::<everything::Command>(&take, |_| None),
            reason,
        ) {
            (Received::Auris(..), None) => {}
            (Received::Answer(answer), Some(reason)) => {
                assert_eq!(answer, Answer::refused(3, 2, reason.into(), 0));
            }
            (got, _) => panic!("{role:?} with {schema:?} for {scope}: {got:?}"),
        }
    }
    // Before Hello as well.
    let mut silent = Connection::new(8, same, Role::Owner);
    let take = bytes(
        2,
        &Take {
            scope: LEASE_HORN,
            time: 1_000,
        },
    );
    let got = silent.receive::<everything::Command>(&take, |_| None);
    let refused = Answer::refused(3, 2, Reason::NotProved.into(), 0);
    assert_eq!(got, Received::Answer(refused));
}

/// The lowest role counts, and every kind that a command can have.
#[test]
fn take_needs_the_lowest_role_of_all_commands_under_the_lease() {
    #[derive(Debug)]
    struct Commands;
    impl<'a> Requests<'a> for Commands {
        const VERSION: [u8; 2] = super::fan::VERSION;

        fn rule(group: u8, kind: u8) -> Option<Rule> {
            let (role, lease) = match (group, kind) {
                (0x40, 1 | 127) => (Role::Owner, 1),
                (0x40, 2) => (Role::User, 2),
                (0x40, 3) => (Role::Owner, 2),
                (0x40, 126) => (Role::Owner, 3),
                _ => return None,
            };
            let (lease, reply) = (Some(lease), 128 + kind);
            Some(Rule { role, lease, reply })
        }

        fn read(_: u8, _: u8, _: &mut Reader<'a>) -> Result<Self, Wrong> {
            Ok(Self)
        }
    }
    #[derive(Debug)]
    struct Last;
    impl<'a> Requests<'a> for Last {
        const VERSION: [u8; 2] = super::fan::VERSION;

        fn rule(group: u8, kind: u8) -> Option<Rule> {
            let (role, lease, reply) = (Role::Owner, Some(1), 255);
            ((group, kind) == (0x40, 127)).then_some(Rule { role, lease, reply })
        }

        fn read(_: u8, _: u8, _: &mut Reader<'a>) -> Result<Self, Wrong> {
            Ok(Self)
        }
    }
    fn taken<C: for<'a> Requests<'a>>(scope: u8) -> bool {
        let take = bytes(2, &Take { scope, time: 1 });
        match user(1).receive::<C>(&take, |_| None) {
            Received::Auris(..) => true,
            Received::Answer(answer) => {
                assert_eq!(answer[4], Reason::NotAllowed as u8);
                false
            }
            Received::Prove(..) | Received::Product(..) => panic!("not a command"),
        }
    }
    assert_eq!([1, 2, 3].map(taken::<Commands>), [false, true, false]);
    assert!(!taken::<Last>(1));
}

/// Only two phones can be connected today. With three, the first one that asked keeps its place.
#[test]
fn a_third_phone_does_not_take_the_turn_of_the_second() {
    let (mut device, mut first, mut second) = asked_for(0);
    let mut third = user(3);
    let answer = device.take(&mut third, LEASE_MOTOR, 1_000);
    assert_eq!(answer, device.refused(Reason::LeaseTaken, 3_000));
    // It has no turn, so it cannot give up that of another one.
    device.release(&mut third, LEASE_MOTOR);
    device.leases.end(&third);
    let answer = device.take(&mut first, LEASE_MOTOR, 1_000);
    assert_eq!(answer, device.refused(Reason::LeaseTaken, 3_000));
    device.now = 4_000;
    assert_eq!(device.end(), Some((LEASE_MOTOR, 1, EndedBy::Time)));
    let mut third = user(4);
    let answer = device.take(&mut third, LEASE_MOTOR, 1_000);
    assert_eq!(answer, device.refused(Reason::LeaseTaken, 2_000));
    let answer = device.take(&mut second, LEASE_MOTOR, 1_000);
    assert_eq!(answer, device.given(LEASE_MOTOR, 1_000));
}

/// Two phones that always want the lease, and one device. The longer of the two `times` is the limit.
/// Returns how long each held it, and the longest time that each waited for it.
fn two_phones(
    start: u32,
    every: [u32; 2],
    times: [u16; 2],
    mut asks: impl FnMut(&mut Device, usize, Option<usize>) -> bool,
) -> ([u32; 2], [u32; 2]) {
    let mut device = device(start);
    device.leases = Leases::new(LEASES, times[0].max(times[1]));
    let mut phones = [user(1), user(2)];
    let (mut held, mut longest) = ([0; 2], [0; 2]);
    let mut since = [None; 2];
    let mut holder: Option<usize> = None;
    let mut on = false;
    for ms in 0..200_000 {
        device.now = start.wrapping_add(ms);
        if let Some(end) = device.leases.next_end(device.now) {
            assert_eq!(holder.take(), Some(end.connection as usize - 1));
            on = false;
        }
        for at in 0..2 {
            // Both can come in the same millisecond, and then the first phone is always the faster one.
            if ms % every[at] != 0 || !asks(&mut device, at, holder) {
                continue;
            }
            let answer = device.take(&mut phones[at], LEASE_MOTOR, times[at]);
            if answer[1] == Given::KIND {
                if holder != Some(at) {
                    assert!(holder.is_none() && !on, "the output was not off");
                    let waited = ms - since[at].take().unwrap_or(ms);
                    longest[at] = longest[at].max(waited);
                }
                (holder, on) = (Some(at), true);
            } else if holder != Some(at) {
                since[at].get_or_insert(ms);
            }
        }
        if let Some(at) = holder {
            held[at] += 1;
        }
    }
    // The last one may still wait.
    for at in 0..2 {
        longest[at] = longest[at].max(200_000 - since[at].unwrap_or(200_000));
    }
    (held, longest)
}

#[test]
fn two_phones_take_turns_and_none_starves() {
    let limit = u32::from(LIMIT);
    for start in [0, u32::MAX - 100_000] {
        // However often each asks. 1,999 ms is just within the time of a turn.
        for every in [[1, 1], [1, 700], [700, 1], [100, 1_999], [1_999, 100]] {
            let (held, longest) = two_phones(start, every, [LIMIT; 2], |_, _, _| true);
            for at in 0..2 {
                assert!(
                    longest[at] <= limit + every[0] + every[1],
                    "{every:?}: {longest:?}"
                );
                assert!(held[at] > 200_000 / 4, "{every:?}: {held:?}");
            }
        }
        // The first one releases early and comes back at once, again and again.
        let mut phones = [user(1), user(2)];
        let (held, longest) = two_phones(start, [100, 1_999], [LIMIT; 2], |device, at, holder| {
            if at == 0 && holder == Some(0) && device.now % 1_000 < 100 {
                device.release(&mut phones[0], LEASE_MOTOR);
                return false;
            }
            true
        });
        assert!(longest[1] <= limit + 1_999, "{longest:?}");
        assert!(held[1] > 200_000 / 4, "{held:?}");
    }
}

/// The second phone never wants to steer. It asks so that the first one cannot.
#[test]
fn a_phone_that_only_annoys_leaves_the_other_its_share() {
    let limit = u32::from(LIMIT);
    for start in [0, u32::MAX - 100_000] {
        // It asks only while the other one steers, and never uses its turn. Each round costs the first phone
        // the 2 seconds of the turn.
        let (held, longest) = two_phones(start, [100, 100], [LIMIT; 2], |_, at, holder| {
            at == 0 || holder == Some(0)
        });
        assert_eq!(held[1], 0);
        assert!(longest[0] <= 2_100, "{longest:?}");
        assert!(held[0] > 200_000 / (limit + 2_200) * limit, "{held:?}");

        // The worst: it uses each turn at its last moment.
        let mut free = 0;
        let (held, longest) = two_phones(start, [100, 1], [LIMIT; 2], |_, at, holder| {
            if at == 1 {
                free = if holder.is_none() { free + 1 } else { 0 };
            }
            at == 0 || holder.is_some() || free > 1_990
        });
        assert!(longest[0] <= limit + 2_200, "{longest:?}");
        let round = 2 * limit + 2_200;
        assert!(held[0] >= 200_000 / round * (limit - 100), "{held:?}");
        assert!(held[1] > limit, "it never used a turn: {held:?}");
    }
}

/// The numbers of the proposal, with the real limit. The second phone uses each turn at its last moment.
#[test]
fn a_phone_that_asks_for_a_short_time_gets_much_less() {
    // What the first phone asks for, and how many percent of the time each of the two then steers.
    for (time, percent) in [
        (LEASE_MS, [46, 45]),
        (5_000, [30, 58]),
        (1_000, [7, 76]),
        (500, [4, 80]),
    ] {
        let mut free = 0;
        let (held, _) = two_phones(0, [100, 1], [time, LEASE_MS], |_, at, holder| {
            if at == 1 {
                free = if holder.is_none() { free + 1 } else { 0 };
            }
            at == 0 || holder.is_some() || free > 1_990
        });
        for at in 0..2 {
            let got = held[at] / 2_000;
            assert!(got.abs_diff(percent[at]) <= 1, "{time}: {held:?}");
        }
    }
}

/// The other phone never comes. With the real limit, that costs 2 seconds after a whole lease, and 12 after
/// one that was given back at once.
#[test]
fn a_turn_that_nobody_uses_costs_more_if_the_lease_ends_early() {
    for early in [false, true] {
        let mut device = device(0);
        device.leases = Leases::new(LEASES, LEASE_MS);
        let (mut first, mut second) = (user(1), user(2));
        device.take(&mut first, LEASE_MOTOR, LEASE_MS);
        device.take(&mut second, LEASE_MOTOR, LEASE_MS);
        let (by, lost) = if early {
            device.release(&mut first, LEASE_MOTOR);
            (EndedBy::Release, 12_000)
        } else {
            device.now = LEASE_MS.into();
            (EndedBy::Time, 2_000)
        };
        assert_eq!(device.end(), Some((LEASE_MOTOR, 1, by)));
        // Nobody holds the lease now, and the answer is still `LeaseTaken`.
        assert_eq!(device.leases.wait_ms(device.now), None);
        let answer = device.take(&mut first, LEASE_MOTOR, LEASE_MS);
        assert_eq!(answer, device.refused(Reason::LeaseTaken, lost));
        device.now += lost - 1;
        let answer = device.take(&mut first, LEASE_MOTOR, LEASE_MS);
        assert_eq!(answer, device.refused(Reason::LeaseTaken, 1));
        device.now += 1;
        let answer = device.take(&mut first, LEASE_MOTOR, LEASE_MS);
        assert_eq!(answer, device.given(LEASE_MOTOR, LEASE_MS));
    }
}

/// The longest times that fit, and clocks that wrap or are a little older.
#[test]
fn a_turn_with_a_clock_at_its_limits() {
    for start in TIMES.into_iter().chain([1 << 31, u32::MAX - 65_535]) {
        let new = || Device {
            leases: Leases::new(LEASES, u16::MAX),
            now: start,
            number: 1,
        };
        let mut device = new();
        let (mut first, mut second) = (user(1), user(2));
        device.take(&mut first, LEASE_MOTOR, u16::MAX);
        let answer = device.take(&mut second, LEASE_MOTOR, u16::MAX);
        assert_eq!(answer, device.refused(Reason::LeaseTaken, 65_535));
        device.release(&mut first, LEASE_MOTOR);
        assert_eq!(device.end(), Some((LEASE_MOTOR, 1, EndedBy::Release)));
        for later in [0, 65_535, 67_534] {
            device.now = start.wrapping_add(later);
            let answer = device.take(&mut first, LEASE_MOTOR, 1);
            assert_eq!(answer, device.refused(Reason::LeaseTaken, 67_535 - later));
        }
        // Another task with an older time does not end the turn.
        device.now = start.wrapping_sub(65_535);
        let answer = device.take(&mut first, LEASE_MOTOR, 1);
        assert_eq!(answer, device.refused(Reason::LeaseTaken, 67_535));
        device.now = start.wrapping_add(67_535);
        let answer = device.take(&mut first, LEASE_MOTOR, 1);
        assert_eq!(answer, device.given(LEASE_MOTOR, 1));

        // Nobody asked for weeks, almost until the clock is there again.
        for later in [1 << 31, u32::MAX - 65_535] {
            let mut device = new();
            let (mut first, mut second) = (user(1), user(2));
            device.take(&mut first, LEASE_MOTOR, 1_000);
            device.take(&mut second, LEASE_MOTOR, 1_000);
            device.release(&mut first, LEASE_MOTOR);
            assert_eq!(device.end(), Some((LEASE_MOTOR, 1, EndedBy::Release)));
            device.now = start.wrapping_add(later);
            let answer = device.take(&mut first, LEASE_MOTOR, 1);
            assert_eq!(answer, device.given(LEASE_MOTOR, 1), "after {later}");
        }

        // The other phone asks with an older time. The holder still has its whole time and no more.
        let mut device = new();
        let (mut first, mut second) = (user(1), user(2));
        device.take(&mut first, LEASE_MOTOR, 5_000);
        device.now = start.wrapping_sub(60_000);
        let answer = device.take(&mut second, LEASE_MOTOR, 1);
        assert_eq!(answer, device.refused(Reason::LeaseTaken, 5_000));
        device.now = start.wrapping_add(4_999);
        let answer = device.take(&mut first, LEASE_MOTOR, 5_000);
        assert_eq!(answer, device.refused(Reason::LeaseTaken, 1));
        device.now = start.wrapping_add(5_000);
        assert_eq!(device.end(), Some((LEASE_MOTOR, 1, EndedBy::Time)));
        let answer = device.take(&mut first, LEASE_MOTOR, 5_000);
        assert_eq!(answer, device.refused(Reason::LeaseTaken, 2_000));
        // A turn that nobody used is forgotten as soon as the program looks, so it does not come back when
        // the clock is there again.
        device.now = start.wrapping_add(7_000);
        assert_eq!(device.end(), None);
        device.now = start.wrapping_add(5_500);
        let answer = device.take(&mut first, LEASE_MOTOR, 5_000);
        assert_eq!(answer, device.given(LEASE_MOTOR, 5_000));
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
