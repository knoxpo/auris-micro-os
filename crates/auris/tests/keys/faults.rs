//! Phones that go, stop or keep silent at a bad moment, and a program that drops them then. Neither the host
//! nor another phone may suffer from that.

use std::{cell::RefCell, rc::Rc};

use auris::{
    bluetooth::NoKey::*,
    embassy_futures::select::{Either, select},
    embassy_time::{Duration, Instant, Timer, with_timeout},
};

use trouble_host::connection::ConnectionEvent;

use super::{
    air::{Air, PAIRING, VALUES},
    cases::{air, also_knows, knows, stops_pairing},
    person::{Person, PhoneConnection},
    world::{Disk, Saw::*, *},
};

pub async fn run() {
    // One alone, to see whether it fails without its fix.
    let only = std::env::var("ONLY").unwrap_or_default();
    macro_rules! each {
        ($($case:ident($($with:expr),*);)*) => {$(
            if only.is_empty() || only == stringify!($case) {
                $case($($with),*).await;
            }
        )*};
    }
    each! {
        dropped_while_it_encrypts();
        dropped_at_the_end_of_its_pairing();
        gone_when_the_key_comes();
        an_unfinished_message_before_the_encryption();
        two_unfinished_messages();
        the_rest_of_an_unknown_message();
        two_for_the_last_place();
        a_place_gets_free();
        never_whole();
    }
    for resolves in [false, true] {
        for ends in [
            Ends::Dropped,
            Ends::OldKey,
            Ends::NoKey,
            Ends::Unfinished,
            Ends::Twice,
        ] {
            each! { a_pairing_that_ends_leaves_nothing(resolves, ends); }
        }
    }
    each! {
        a_slow_pairing();
        messages_that_do_not_count();
        never_says_its_address();
    }
}

fn secret(person: &Person) -> [u8; 16] {
    person.key.borrow().as_ref().unwrap().ltk.to_le_bytes()
}

/// The controller says that the connection is encrypted right before it says that it has ended.
async fn dropped_while_it_encrypts() {
    let known = Person::new(1);
    let disk = knows(&known, false).await;
    device(disk, air(false), async |world| {
        let air = world.air;
        air.sides[1].is_slow.set(true);
        let work = async |_: &PhoneConnection<'_>| {
            Timer::after_millis(5).await;
            air.encrypt(1, secret(&known));
            Timer::after_millis(5).await;
            world.drop_phones().await;
        };
        known.meet(air, 1, work).await;
        air.sides[1].is_slow.set(false);
        assert_eq!(world.saw(), []);
        assert!(known.visit(air, 1).await);
        assert_eq!(world.saw(), [Known(0)]);
    })
    .await;
}

/// The same for a new phone.
async fn dropped_at_the_end_of_its_pairing() {
    let known = Person::new(1);
    let disk = knows(&known, false).await;
    for person in [Person::new, Person::hidden] {
        device(disk.restart(), air(false), async |world| {
            let air = world.air;
            world.button();
            air.sides[1].is_slow.set(true);
            let work = async |connection: &PhoneConnection<'_>| {
                connection.request_security().unwrap();
                Timer::after_millis(20).await;
                world.drop_phones().await;
            };
            person(2).meet(air, 1, work).await;
            air.sides[1].is_slow.set(false);
            assert!(known.visit(air, 1).await);
            assert_eq!(world.saw(), [Known(0)]);
            assert!(person(3).visit(air, 1).await);
            assert_eq!(world.saw(), [Paired, Stored]);
        })
        .await;
    }
}

/// The controller refuses the key, because the connection has just ended.
async fn gone_when_the_key_comes() {
    let known = Person::new(1);
    let disk = knows(&known, false).await;
    device(disk, air(false), async |world| {
        let air = world.air;
        air.sides[1].vanishes.set(true);
        // Anyone can do this. It needs only the address of a known phone.
        let work = async |_: &PhoneConnection<'_>| {
            air.encrypt(1, [9; 16]);
            Timer::after_millis(20).await;
        };
        Person::new(1).meet(air, 1, work).await;
        air.sides[1].vanishes.set(false);
        assert!(known.visit(air, 1).await);
        assert_eq!(world.saw(), [Known(0)]);
    })
    .await;
}

/// A phone encrypts in the middle of a message, which can be an accident. It counts when the message is whole.
async fn an_unfinished_message_before_the_encryption() {
    let (known, new) = (Person::new(1), Person::new(2));
    let disk = knows(&known, false).await;
    device(disk, air(false), async |world| {
        let air = world.air;
        world.button();
        // Asks for the open value, in two parts.
        let question = [8, 1, 0, 0xFF, 0xFF, 0x1A, 0x2A];
        let in_the_middle = async |side: usize, key| {
            air.begin(side, VALUES, 7, &question[..3]);
            air.encrypt(side, key);
            Timer::after_millis(20).await;
            assert_eq!(world.saw(), []);
            air.values(side);
            air.go_on(side, &question[3..]);
            Timer::after_millis(20).await;
            assert!(air.values(side).iter().any(|m| m.last() == Some(&7)));
            assert_eq!(world.saw().len(), 1);
            assert!(reads_secret(air, side).await);
        };
        new.meet(air, 1, async |connection| {
            assert!(new.secure(connection).await);
            Timer::after_millis(2 * STORING_MS).await;
            assert_eq!(world.saw(), [Paired, Stored]);
            in_the_middle(1, secret(&new)).await;
            let other = async |_: &PhoneConnection<'_>| {
                Timer::after_millis(5).await;
                in_the_middle(2, secret(&known)).await;
            };
            known.meet(air, 2, other).await;
        })
        .await;
    })
    .await;
}

/// The message never gets whole, and the phone gets nothing for its key.
async fn never_whole() {
    let known = Person::new(1);
    let disk = knows(&known, false).await;
    device(disk, air(false), async |world| {
        let air = world.air;
        let work = async |_: &PhoneConnection<'_>| {
            Timer::after_millis(5).await;
            air.begin(1, VALUES, 60, &[0x12, 3, 0, 1]);
            air.encrypt(1, secret(&known));
            Timer::after_millis(20).await;
            assert!(!reads_secret(air, 1).await);
        };
        known.meet(air, 1, work).await;
        assert_eq!(world.saw(), []);
        assert!(known.visit(air, 1).await);
        assert_eq!(world.saw(), [Known(0)]);
    })
    .await;
}

/// The host disconnects a phone that begins a message before the last one is whole. The end of the encryption
/// comes right behind that.
async fn two_unfinished_messages() {
    let known = Person::new(1);
    let disk = knows(&known, false).await;
    device(disk, air(false), async |world| {
        let air = world.air;
        let work = async |connection: &PhoneConnection<'_>| {
            Timer::after_millis(5).await;
            air.sides[1].is_slow.set(true);
            air.encrypt(1, secret(&known));
            Timer::after_millis(5).await;
            for _ in 0..2 {
                air.begin(1, VALUES, 60, &[0x12, 3, 0, 1]);
            }
            Timer::after_millis(20).await;
            assert!(!connection.is_connected());
        };
        known.meet(air, 1, work).await;
        air.sides[1].is_slow.set(false);
        assert!(known.visit(air, 1).await);
        assert_eq!(world.saw(), [Known(0)]);
    })
    .await;
}

/// The device does not take the start of these messages, so it must not stumble over the rest.
async fn the_rest_of_an_unknown_message() {
    device(Disk::new(), air(false), async |world| {
        let air = world.air;
        let work = async |connection: &PhoneConnection<'_>| {
            Timer::after_millis(5).await;
            air.begin(1, 0x3F, 30, &[1; 10]);
            air.go_on(1, &[1; 20]);
            // Too long for the host.
            air.sides[0].give(&[2, 0x40, 0x20, 5, 0, 0, 2, VALUES, 0, 0x12]);
            for _ in 0..3 {
                air.go_on(1, &[1; 200]);
            }
            Timer::after_millis(5).await;
            assert!(connection.is_connected());
            assert!(reads_open(air, 1).await);
        };
        Person::new(1).meet(air, 1, work).await;
    })
    .await;
}

/// Two new phones are here while there is one place left. Only the first may hear that its key is kept.
async fn two_for_the_last_place() {
    let mut disk = Disk::new();
    for n in 1..=3 {
        disk = also_knows(disk, &Person::hidden(n), false).await;
    }
    // The second pairs after the first was stored, or while that lasts.
    for wait in [2 * STORING_MS, 0] {
        let (fourth, fifth) = (Person::hidden(4), Person::hidden(5));
        device(disk.restart(), air(false), async |world| {
            world.button();
            let air = world.air;
            fourth
                .meet(air, 1, async |first| {
                    let work = async |second: &PhoneConnection<'_>| {
                        assert!(fourth.secure(first).await);
                        Timer::after_millis(wait).await;
                        assert!(fifth.secure(second).await);
                        Timer::after_millis(2 * STORING_MS).await;
                    };
                    fifth.meet(air, 2, work).await;
                })
                .await;
            let mut saw = world.saw();
            saw.retain(|s| *s != Stored);
            assert_eq!(saw, [Paired, Paired, NoKey(NotKept)]);
            assert!(fourth.key.borrow().is_some());
            assert!(
                fifth.key.borrow().is_none(),
                "it heard that its key is kept"
            );
            world.close();
            assert!(fourth.visit(air, 1).await);
            assert_eq!(world.saw(), [Known(3)]);
        })
        .await;
    }
}

/// The program forgets a phone that is connected and has lost its key. Now it can pair and be stored.
async fn a_place_gets_free() {
    let person = Person::new(1);
    let disk = knows(&person, false).await;
    device(disk, air(false), async |world| {
        person.key.take();
        person
            .meet(world.air, 1, async |connection| {
                Timer::after_millis(5).await;
                world.with_disk(|disk| *disk = Disk::new());
                world.button();
                assert!(person.secure(connection).await);
                Timer::after_millis(2 * STORING_MS).await;
                assert_eq!(world.saw(), [Paired, Stored]);
            })
            .await;
        world.close();
        assert!(person.visit(world.air, 1).await);
        assert_eq!(world.saw(), [Known(0)]);
    })
    .await;
}

#[derive(Clone, Copy, PartialEq)]
enum Ends {
    /// The program drops the phone.
    Dropped,
    /// The phone uses its old key.
    OldKey,
    /// It has never paired, and uses any key.
    NoKey,
    /// It goes in the middle of a message.
    Unfinished,
    /// It begins another message in the middle of one.
    Twice,
}

/// A phone with changing addresses begins to pair, and that ends in the middle. The host must not mix it up with
/// the next phone.
async fn a_pairing_that_ends_leaves_nothing(resolves: bool, ends: Ends) {
    let (known, other) = (Person::hidden(1), Person::hidden(2));
    let disk = knows(&known, resolves).await;
    let disk = also_knows(disk, &other, resolves).await;
    for next_is_new in [false, true] {
        device(disk.restart(), air(resolves), async |world| {
            let air = world.air;
            world.button();
            let old = known.key.take();
            let key = old.as_ref().unwrap().ltk.to_le_bytes();
            stops_pairing(air, 1, 2);
            let work = async |connection: &PhoneConnection<'_>| {
                let _ = connection.request_security();
                Timer::after_millis(5).await;
                match ends {
                    Ends::Dropped => world.drop_phones().await,
                    Ends::OldKey | Ends::NoKey => {
                        air.encrypt(1, key);
                        Timer::after_millis(20).await;
                        assert!(!connection.is_connected());
                    }
                    Ends::Unfinished => air.begin(1, VALUES, 60, &[0x12, 3, 0, 1]),
                    Ends::Twice => {
                        air.begin(1, VALUES, 60, &[0x12, 3, 0, 1]);
                        air.begin(1, VALUES, 60, &[0x12, 3, 0, 1]);
                        Timer::after_millis(20).await;
                        assert!(!connection.is_connected());
                    }
                }
            };
            if ends == Ends::NoKey {
                Person::hidden(4).meet(air, 1, work).await;
            } else {
                known.meet(air, 1, work).await;
            }
            known.key.replace(old);
            air.sides[1].change.take();
            assert!(!world.saw().contains(&Paired));
            if next_is_new {
                assert!(Person::new(3).visit(air, 1).await);
                assert_eq!(world.saw(), [Paired, Stored]);
            }
            for (place, person) in [&known, &other].into_iter().enumerate() {
                assert!(person.visit(air, 1).await);
                assert_eq!(world.saw(), [Known(place)]);
            }
        })
        .await;
    }
}

/// The known phone tries again and again. Says after how many seconds it got in.
async fn gets_in(world: &World<'_, '_>, known: &Person, start: Instant) -> u64 {
    while !known.visit(world.air, 2).await {
        Timer::after_secs(1).await;
        assert!(start.elapsed().as_secs() < 300, "it never gets in");
    }
    start.elapsed().as_secs()
}

/// A stranger waits for 25 seconds before each of its messages. Nobody else gets in meanwhile.
async fn a_slow_pairing() {
    let known = Person::new(1);
    let disk = knows(&known, false).await;
    device(disk, air(false), async |world| {
        let air = world.air;
        world.button();
        let held = Rc::new(RefCell::new(Vec::new()));
        let keeps = held.clone();
        air.sides[1].change.replace(Some(Box::new(move |packet| {
            if packet[7] == PAIRING {
                keeps.borrow_mut().push(packet.clone());
                packet[7] = 0x3F;
            }
        })));
        let work = async |connection: &PhoneConnection<'_>| {
            connection.request_security().unwrap();
            Timer::after_millis(5).await;
            let start = Instant::now();
            let sends = async {
                loop {
                    for packet in held.take() {
                        air.sides[0].give(&packet);
                    }
                    Timer::after_secs(25).await;
                }
            };
            let sends = select(sends, gets_in(world, &known, start));
            let Either::Second(took) = sends.await;
            assert!((28..=36).contains(&took), "{took}");
            assert!(!connection.is_connected());
        };
        Person::new(3).meet(air, 1, work).await;
        assert_eq!(world.saw(), [PairingFailed, Known(0)]);
    })
    .await;
}

/// The host has given up, and ignores what still comes. That must not make the pairing last longer.
async fn messages_that_do_not_count() {
    let known = Person::new(1);
    let disk = knows(&known, false).await;
    device(disk, air(false), async |world| {
        let air: &Air = world.air;
        world.button();
        stops_pairing(air, 1, 1);
        let work = async |connection: &PhoneConnection<'_>| {
            connection.request_security().unwrap();
            Timer::after_millis(20).await;
            world.close();
            let start = Instant::now();
            Timer::after_secs(20).await;
            air.begin(1, PAIRING, 65, &[0x0C, 1, 2, 3]);
            Timer::after_secs(9).await;
            assert!(!known.visit(air, 2).await);
            for _ in 0..4 {
                if connection.is_connected() {
                    air.go_on(1, &[1; 20]);
                }
                Timer::after_secs(1).await;
            }
            let took = gets_in(world, &known, start).await;
            assert!(took <= 36, "{took}");
            assert!(!connection.is_connected());
        };
        Person::new(3).meet(air, 1, work).await;
        assert_eq!(world.saw(), [PairingFailed, Known(0)]);
    })
    .await;
}

/// A phone is encrypted, but never says its address. Without an end, the program would never hear of it.
async fn never_says_its_address() {
    device(Disk::new(), air(false), async |world| {
        let air = world.air;
        world.button();
        air.sides[1].change.replace(Some(Box::new(|packet| {
            if packet[7] == PAIRING && [8, 9].contains(&packet[9]) {
                packet[7] = 0x3F;
            }
        })));
        let work = async |connection: &PhoneConnection<'_>| {
            connection.request_security().unwrap();
            Timer::after_millis(50).await;
            world.close();
            // The documentation says so.
            assert!(reads_secret(air, 1).await);
            assert_eq!(world.saw(), []);
            // Nothing else happens that could wake the device.
            let start = Instant::now();
            let ends = async {
                while !matches!(
                    connection.next().await,
                    ConnectionEvent::Disconnected { .. }
                ) {}
            };
            let ended = with_timeout(Duration::from_secs(60), ends).await;
            let took = start.elapsed().as_secs();
            assert!(ended.is_ok() && (30..=32).contains(&took), "{took}");
        };
        Person::new(3).meet(air, 1, work).await;
        assert_eq!(world.saw(), [PairingFailed]);
    })
    .await;
}
