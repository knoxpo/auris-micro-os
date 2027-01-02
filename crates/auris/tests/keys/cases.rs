//! What has to be true for a device that remembers phones.

use std::cell::{Cell, RefCell};

use auris::{
    bluetooth::NoKey::*,
    embassy_futures::join::join,
    embassy_time::{Instant, Timer},
};

use super::{
    air::{Air, PAIRING, VALUES},
    flash::Damage,
    person::{Person, PhoneConnection},
    world::{Disk, Saw::*, *},
};

pub fn air(resolves: bool) -> &'static Air {
    // Never freed, because the test ends soon.
    Box::leak(Box::new(Air::new(resolves)))
}

pub async fn run() {
    for resolves in [false, true] {
        for person in [Person::new, Person::hidden] {
            comes_back(resolves, person).await;
            others_while_a_paired_phone_is_here(resolves, person).await;
            a_key_comes_in_the_middle_of_a_pairing(resolves, person).await;
        }
        a_stranger_with_the_address_of_a_known_phone(resolves).await;
        for longer in [false, true] {
            the_phone_has_forgotten_the_device(resolves, longer).await;
        }
        a_false_claim(resolves).await;
        a_removed_phone(resolves).await;
    }
    a_weaker_pairing().await;
    more_phones_than_places().await;
    phones_that_cannot_be_remembered().await;
    the_device_has_forgotten_the_phone().await;
    encrypted_again().await;
    the_old_key_in_the_middle_of_a_new_pairing().await;
    wrong_messages().await;
    messages_in_the_pairing_of_another_phone().await;
    a_pairing_that_stops().await;
    the_radio_does_not_wait_for_flash().await;
    subscriptions().await;
    power_cuts().await;
}

/// The main thing: a known phone comes back after a restart without the button, and a new one does not get in.
async fn comes_back(resolves: bool, person: fn(u8) -> Person) {
    let (known, new) = (person(1), person(2));
    let mut disk = device(Disk::new(), air(resolves), async |world| {
        // Nobody has pressed the button.
        assert!(!known.visit(world.air, 1).await);
        assert_eq!(world.saw(), []);
        world.button();
        assert!(known.visit(world.air, 1).await);
        Timer::after_millis(2 * STORING_MS).await;
        assert_eq!(world.saw(), [Paired, Stored]);
        world.close();
        assert!(known.visit(world.air, 1).await);
        assert_eq!(world.saw(), [Known(0)]);
    })
    .await;
    // `crates/pairing` compares the kind and address of phones, and looks for them here.
    let stored = disk.keys()[0].as_ref().unwrap().to_bytes();
    assert_eq!((stored[1], &stored[2..8]), (0, &known.own[..]));
    device(disk, air(resolves), async |world| {
        assert!(!new.visit(world.air, 1).await);
        assert_eq!(world.saw(), []);
        for _ in 0..2 {
            assert!(known.visit(world.air, 1).await);
            assert_eq!(world.saw(), [Known(0)]);
        }
        // With and without help of the controller.
        assert_eq!(world.air.told.get() > 0, resolves && known.hides());
        assert!(!new.visit(world.air, 2).await);
        assert_eq!(world.saw(), []);
    })
    .await;
}

/// A device that knows this phone in its first place.
pub async fn knows(person: &Person, resolves: bool) -> Disk {
    also_knows(Disk::new(), person, resolves).await
}
pub async fn also_knows(disk: Disk, person: &Person, resolves: bool) -> Disk {
    device(disk, air(resolves), async |world| {
        world.button();
        assert!(person.visit(world.air, 1).await);
        Timer::after_millis(2 * STORING_MS).await;
        assert_eq!(world.saw(), [Paired, Stored]);
    })
    .await
}

/// The host keeps the last pairing of any phone, and ends when another phone encrypts then.
async fn others_while_a_paired_phone_is_here(resolves: bool, person: fn(u8) -> Person) {
    let (known, new) = (person(1), person(2));
    let disk = knows(&known, resolves).await;
    device(disk, air(resolves), async |world| {
        world.button();
        let air = world.air;
        new.meet(air, 1, async |connection| {
            assert!(new.secure(connection).await);
            Timer::after_millis(2 * STORING_MS).await;
            assert_eq!(world.saw(), [Paired, Stored]);
            assert!(known.visit(air, 2).await);
            assert_eq!(world.saw(), [Known(0)]);
            assert!(reads_secret(air, 1).await);
        })
        .await;
        // The other way round.
        known
            .meet(air, 1, async |connection| {
                assert!(known.secure(connection).await);
                assert!(new.visit(air, 2).await);
                assert_eq!(world.saw(), [Known(0), Known(1)]);
                assert!(person(3).visit(air, 2).await);
                assert_eq!(world.saw(), [Paired, Stored]);
                assert!(reads_secret(air, 1).await);
            })
            .await;
    })
    .await;
}

/// Keeps back everything that this phone sends after its first messages for pairing.
pub fn stops_pairing(air: &Air, side: usize, after: usize) {
    let left = Cell::new(after);
    air.sides[side].change.replace(Some(Box::new(move |packet| {
        if packet[7] != PAIRING {
            return;
        }
        match left.get() {
            // A channel that nobody uses.
            0 => packet[7] = 0x3F,
            n => left.set(n - 1),
        }
    })));
}

/// The host can pair only one phone, and can do nothing else about keys meanwhile.
async fn a_key_comes_in_the_middle_of_a_pairing(resolves: bool, person: fn(u8) -> Person) {
    let (known, new) = (person(1), person(2));
    let disk = knows(&known, resolves).await;
    device(disk, air(resolves), async |world| {
        world.button();
        let air = world.air;
        stops_pairing(air, 1, 2);
        new.meet(air, 1, async |connection| {
            connection.request_security().unwrap();
            Timer::after_millis(20).await;
            // The known phone loses its connection, and nothing else happens.
            let visit = async |connection: &PhoneConnection<'_>| {
                assert!(connection.request_security().is_ok());
                Timer::after_millis(20).await;
                assert!(!connection.is_connected());
                assert!(!reads_secret(air, 2).await);
            };
            known.meet(air, 2, visit).await;
            assert!(connection.is_connected());
            // Neither can another new one pair.
            assert!(!person(3).visit(air, 2).await);
        })
        .await;
        world.saw();
        air.sides[1].change.take();
        assert!(known.visit(air, 2).await);
        assert_eq!(world.saw(), [Known(0)]);
        assert!(new.visit(air, 1).await);
        assert_eq!(world.saw(), [Paired, Stored]);
    })
    .await;
}

/// It has the address, but not the key.
async fn a_stranger_with_the_address_of_a_known_phone(resolves: bool) {
    let known = Person::new(1);
    let disk = knows(&known, resolves).await;
    let before = disk.flash.data.clone();
    let stranger = Person::new(1);
    let disk = device(disk, air(resolves), async |world| {
        let air = world.air;
        // It cannot pair, and it cannot guess the key.
        assert!(!stranger.visit(air, 1).await);
        let mut wrong = known.key.borrow().clone().unwrap();
        wrong.ltk = trouble_host::LongTermKey::from_le_bytes([9; 16]);
        stranger.key.replace(Some(wrong));
        stranger
            .meet(air, 1, async |connection| {
                let _ = connection.request_security();
                Timer::after_millis(50).await;
                assert!(!reads_secret(air, 1).await);
            })
            .await;
        assert_eq!(world.saw(), []);
        assert!(known.visit(air, 1).await);
        assert_eq!(world.saw(), [Known(0)]);

        // Two of it at once are too much for the host, so the second one is sent away.
        known
            .meet(air, 1, async |connection| {
                assert!(known.secure(connection).await);
                stranger
                    .meet(air, 2, async |connection| {
                        Timer::after_millis(5).await;
                        assert!(!connection.is_connected());
                    })
                    .await;
                assert!(reads_secret(air, 1).await);
            })
            .await;
        assert_eq!(world.saw(), [Known(0)]);

        // While pairing is open, anyone can pair. But it is not the known phone, and does not take its place.
        stranger.key.take();
        world.button();
        stranger
            .meet(air, 1, async |connection| {
                assert!(stranger.secure(connection).await);
                assert_eq!(
                    world.saw(),
                    [
                        Paired,
                        NoKey(Taken {
                            place: 0,
                            key: None
                        })
                    ]
                );
                assert!(
                    stranger.key.borrow().is_none(),
                    "it heard that its key is kept"
                );
            })
            .await;
        world.close();
        assert!(!stranger.visit(air, 1).await);
        assert_eq!(world.saw(), []);
        assert!(known.visit(air, 1).await);
        assert_eq!(world.saw(), [Known(0)]);
    })
    .await;
    assert!(disk.flash.data == before);
    device(disk, air(resolves), async |world| {
        assert!(!stranger.visit(world.air, 1).await);
        assert!(known.visit(world.air, 1).await);
        assert_eq!(world.saw(), [Known(0)]);
    })
    .await;
}

/// For the device, this is the same as the stranger above.
async fn the_phone_has_forgotten_the_device(resolves: bool, longer: bool) {
    let person = Person::hidden(1);
    let disk = knows(&person, resolves).await;
    device(disk, air(resolves), async |world| {
        world.air.longer.set(longer);
        let old = person.key.take();
        assert!(!person.visit(world.air, 1).await);
        assert_eq!(world.saw(), []);
        world.button();
        assert!(person.visit(world.air, 1).await);
        assert_eq!(
            world.saw(),
            [
                Paired,
                NoKey(Taken {
                    place: 0,
                    key: None
                })
            ]
        );
        // It starts once more, and goes in the middle of that. Others can still pair.
        person.key.take();
        stops_pairing(world.air, 1, 2);
        let begins = async |connection: &PhoneConnection<'_>| {
            let _ = connection.request_security();
            Timer::after_millis(5).await;
        };
        person.meet(world.air, 1, begins).await;
        world.air.sides[1].change.take();
        let other = Person::new(2);
        other.wants_to_be_known.set(false);
        assert!(other.visit(world.air, 1).await);
        world.saw();
        world.close();
        assert!(!person.visit(world.air, 1).await);
        // Its old key still works.
        person.key.replace(old);
        assert!(person.visit(world.air, 1).await);
        assert_eq!(world.saw(), [Known(0)]);
        // The program can forget it, and then it is a new one.
        world.with_disk(|disk| *disk = Disk::new());
        person.key.take();
        world.button();
        assert!(person.visit(world.air, 1).await);
        Timer::after_millis(2 * STORING_MS).await;
        assert_eq!(world.saw(), [Paired, Stored]);
    })
    .await;
}

/// Makes a phone say that this address is its own, at the end of its pairing.
fn claims(air: &Air, side: usize, address: [u8; 6]) {
    air.sides[side].change.replace(Some(Box::new(move |packet| {
        if packet[7] == PAIRING && packet[9] == 9 {
            packet[11..].copy_from_slice(&address);
        }
    })));
}

/// The same in two packets, which the host puts together.
fn claims_in_parts(air: &'static Air, side: usize, address: [u8; 6]) {
    air.sides[side].change.replace(Some(Box::new(move |packet| {
        if packet[7] == PAIRING && packet[9] == 9 {
            packet[11..].copy_from_slice(&address);
            let rest = packet.split_off(12);
            packet[3] = 7;
            air.sides[0].give(packet);
            *packet = [&[2, packet[1], 0x10, rest.len() as u8, 0], &rest[..]].concat();
        }
    })));
}

/// A phone pairs as itself, and then says that it is another one.
async fn a_false_claim(resolves: bool) {
    let known = Person::hidden(1);
    let disk = knows(&known, resolves).await;
    device(disk, air(resolves), async |world| {
        let air = world.air;
        world.button();
        let here = Person::new(3);
        // More often than there are connections, because each one could cost a place for good.
        for _ in 0..4 {
            claims(air, 1, known.own);
            Person::new(2).meet(air, 1, claim_fails).await;
            claims(air, 1, here.own);
            here.meet(air, 2, async |_| {
                Person::new(2).meet(air, 1, claim_fails).await;
            })
            .await;
            // The same if its address changes, so that it could be anyone.
            claims(air, 1, known.own);
            Person::hidden(2).meet(air, 1, claim_fails).await;
            claims(air, 1, here.own);
            here.meet(air, 2, async |_| {
                Person::hidden(2).meet(air, 1, claim_fails).await;
            })
            .await;
            claims_in_parts(air, 1, here.own);
            here.meet(air, 2, async |_| {
                Person::hidden(2).meet(air, 1, claim_fails).await;
            })
            .await;
            // One of nobody that does not fit to the address that it uses.
            claims(air, 1, [7; 6]);
            Person::new(2).meet(air, 1, claim_fails).await;
        }
        let saw = world.saw();
        assert!(
            !saw.contains(&Stored) && !saw.contains(&Known(0)),
            "{saw:?}"
        );
        air.sides[1].change.take();
        assert!(known.visit(air, 1).await);
        assert_eq!(world.saw(), [Known(0)]);
        // There are still three connections.
        let all = async |_: &PhoneConnection<'_>| {
            here.meet(air, 2, async |_| {
                Person::new(4).meet(air, 3, async |_| {}).await;
            })
            .await;
        };
        known.meet(air, 1, all).await;
        let count = world.saw_all().iter().filter(|s| **s == Phone).count();
        assert_eq!(count, 3);
    })
    .await;
}

async fn claim_fails(connection: &PhoneConnection<'_>) {
    connection.request_security().unwrap();
    Timer::after_millis(50).await;
}

/// The owner removes another phone.
async fn a_removed_phone(resolves: bool) {
    let (owner, other) = (Person::hidden(1), Person::hidden(2));
    let disk = knows(&owner, resolves).await;
    let disk = also_knows(disk, &other, resolves).await;
    let only_the_owner = async |world: &World<'_, '_>| {
        assert!(!other.visit(world.air, 1).await);
        assert_eq!(world.saw(), []);
        assert!(owner.visit(world.air, 1).await);
        assert_eq!(world.saw(), [Known(0)]);
    };
    let disk = device(disk, air(resolves), async |world| {
        other
            .meet(world.air, 2, async |connection| {
                assert!(other.secure(connection).await);
                assert_eq!(world.saw(), [Known(1)]);
                assert!(world.with_disk(|disk| disk.forget_others(1)));
            })
            .await;
        only_the_owner(world).await;
    })
    .await;
    device(disk, air(resolves), only_the_owner).await;
}

/// A phone, or somebody between the two, asks for less than the device wants.
async fn a_weaker_pairing() {
    let known = Person::new(1);
    let disk = knows(&known, true).await;
    device(disk, air(true), async |world| {
        world.button();
        type Weaker = fn(&mut [u8]);
        let weaker: [Weaker; 2] = [
            // The old pairing, which others can listen to. In the request: what the phone wants, and the
            // length of the key.
            |request| request[3] &= !8,
            |request| request[4] = 7,
        ];
        for weaker in weaker {
            let change = move |packet: &mut Vec<u8>| {
                if packet[7] == PAIRING && packet[9] == 1 {
                    weaker(&mut packet[9..]);
                }
            };
            for person in [Person::new(1), Person::new(2)] {
                let changed = Box::new(change);
                world.air.sides[1].change.replace(Some(changed));
                assert!(!person.visit(world.air, 1).await);
                assert_eq!(world.saw(), [PairingFailed]);
            }
        }
        world.air.sides[1].change.take();
        assert!(known.visit(world.air, 1).await);
        assert_eq!(world.saw(), [Known(0)]);
    })
    .await;
}

async fn more_phones_than_places() {
    let people: Vec<_> = (1..=4).map(Person::hidden).collect();
    let mut disk = Disk::new();
    for person in &people {
        disk = also_knows(disk, person, false).await;
    }
    let before = disk.flash.data.clone();
    let fifth = Person::hidden(5);
    let disk = device(disk, air(false), async |world| {
        world.button();
        fifth
            .meet(world.air, 1, async |connection| {
                assert!(fifth.secure(connection).await);
                assert!(
                    fifth.key.borrow().is_none(),
                    "it heard that its key is kept"
                );
                assert_eq!(world.saw(), [Paired, NoKey(NotKept)]);
                // Meanwhile the others still come.
                assert!(people[3].visit(world.air, 2).await);
                assert_eq!(world.saw(), [Known(3)]);
            })
            .await;
    })
    .await;
    assert!(disk.flash.data == before);
    device(disk, air(false), async |world| {
        assert!(!fifth.visit(world.air, 1).await);
        for (place, person) in people.iter().enumerate() {
            assert!(person.visit(world.air, 1).await);
            assert_eq!(world.saw(), [Known(place)]);
        }
    })
    .await;
}

async fn phones_that_cannot_be_remembered() {
    device(Disk::new(), air(false), async |world| {
        world.button();
        // It does not want that.
        let person = Person::new(1);
        person.wants_to_be_known.set(false);
        assert!(person.visit(world.air, 1).await);
        assert_eq!(world.saw(), [Paired, NoKey(NotKept)]);
        // It hides its address, and does not say what its real one is.
        let person = Person::hidden(2);
        world.air.sides[1]
            .change
            .replace(Some(Box::new(|packet: &mut Vec<u8>| {
                if packet[7] == PAIRING && packet[9] == 1 {
                    packet[14] &= !2;
                }
            })));
        assert!(person.visit(world.air, 1).await);
        assert_eq!(world.saw(), [Paired, NoKey(NotKept)]);
    })
    .await;
}

async fn the_device_has_forgotten_the_phone() {
    let person = Person::hidden(1);
    knows(&person, true).await;
    device(Disk::new(), air(true), async |world| {
        person
            .meet(world.air, 1, async |connection| {
                let _ = connection.request_security();
                Timer::after_millis(50).await;
                assert!(!connection.is_connected(), "the device ends it");
            })
            .await;
        assert_eq!(world.saw(), []);
        // And the device goes on.
        let new = Person::new(2);
        world.button();
        assert!(new.visit(world.air, 1).await);
    })
    .await;
}

/// A phone may encrypt anew at any time. This ended the host after a pairing.
async fn encrypted_again() {
    let person = Person::new(1);
    let disk = device(Disk::new(), air(false), async |world| {
        world.button();
        person
            .meet(world.air, 1, async |connection| {
                assert!(person.secure(connection).await);
                let key = person.key.borrow().as_ref().unwrap().ltk.to_le_bytes();
                world.air.encrypt(1, key);
                Timer::after_millis(2 * STORING_MS).await;
                assert!(reads_secret(world.air, 1).await);
                assert!(world.saw().starts_with(&[Paired, Stored]));
                // Now it is known.
                world.air.encrypt(1, key);
                Timer::after_millis(5).await;
                assert_eq!(world.saw(), [Known(0)]);
            })
            .await;
    })
    .await;
    device(disk, air(false), async |world| {
        assert!(person.visit(world.air, 1).await);
        assert_eq!(world.saw(), [Known(0)]);
    })
    .await;
}

/// One phone pairs. Another one sends all kinds of messages for pairing before each of its messages.
async fn messages_in_the_pairing_of_another_phone() {
    let (person, noisy) = (Person::new(1), Person::new(2));
    device(Disk::new(), air(false), async |world| {
        world.button();
        let air = world.air;
        air.sides[1].change.replace(Some(Box::new(|packet| {
            if packet[7] != PAIRING {
                return;
            }
            air.send(2, PAIRING, &[1, 3, 0, 9, 16, 2, 2]);
            air.send(2, PAIRING, &[5, 8]);
            for kind in 1..=0x0E {
                air.send(2, PAIRING, &[&[kind][..], &[3; 16]].concat());
            }
        })));
        noisy
            .meet(air, 2, async |connection| {
                air.sides[2].deaf.set(true);
                assert!(person.visit(air, 1).await);
                assert!(connection.is_connected());
                let mut saw = world.saw();
                saw.retain(|s| *s != PairingFailed);
                assert_eq!(saw, [Paired, Stored]);
            })
            .await;
        air.sides[1].change.take();
    })
    .await;
}

/// A phone replaces one of its own messages for pairing. Whatever it says instead, and however short, the
/// device goes on.
async fn wrong_messages() {
    let known = Person::new(1);
    let disk = knows(&known, false).await;
    device(disk, air(false), async |world| {
        world.button();
        let air = world.air;
        for kind in 0..=0x10 {
            for after in 0..=2 {
                for length in [1, 2, 7, 17, 64, 65] {
                    let left = Cell::new(Some(after));
                    let odd = Box::new(move |packet: &mut Vec<u8>| {
                        if packet[7] != PAIRING {
                            return;
                        }
                        if left.get() == Some(0) {
                            packet.truncate(9);
                            packet.resize(9 + length, 3);
                            packet[9] = kind;
                            packet[3] = 4 + length as u8;
                            packet[5] = length as u8;
                        }
                        left.set(
                            left.get()
                                .and_then(|n: i32| n.checked_sub(1))
                                .filter(|n| *n >= 0),
                        );
                    });
                    air.sides[1].change.replace(Some(odd));
                    let odd = Person::new(3);
                    odd.meet(air, 1, async |connection| {
                        let _ = connection.request_security();
                        Timer::after_millis(5).await;
                    })
                    .await;
                }
            }
            air.sides[1].change.take();
            assert!(known.visit(air, 1).await, "{kind}");
            assert_eq!(world.saw().last(), Some(&Known(0)));
        }
        // Now a new one can still pair.
        assert!(Person::new(4).visit(air, 1).await);
    })
    .await;
}

/// The phone starts to pair anew, and encrypts with its old key in the middle of that.
async fn the_old_key_in_the_middle_of_a_new_pairing() {
    let person = Person::new(1);
    let disk = knows(&person, false).await;
    device(disk, air(false), async |world| {
        world.button();
        let old = person.key.take();
        let key = old.as_ref().unwrap().ltk.to_le_bytes();
        stops_pairing(world.air, 1, 2);
        person
            .meet(world.air, 1, async |connection| {
                let _ = connection.request_security();
                Timer::after_millis(5).await;
                world.air.encrypt(1, key);
                Timer::after_millis(5).await;
                assert!(!connection.is_connected());
            })
            .await;
        world.air.sides[1].change.take();
        world.saw();
        person.key.replace(old);
        assert!(person.visit(world.air, 1).await);
        assert_eq!(world.saw(), [Known(0)]);
    })
    .await;
}

/// Nobody else could pair or come back while this lasts, so it ends.
async fn a_pairing_that_stops() {
    let (known, new) = (Person::new(1), Person::new(2));
    let disk = knows(&known, false).await;
    device(disk, air(false), async |world| {
        world.button();
        let air = world.air;
        stops_pairing(air, 1, 2);
        let stopped = Person::new(3);
        let stopped = stopped.meet(air, 1, async |connection| {
            let _ = connection.request_security();
            let start = Instant::now();
            while connection.is_connected() {
                Timer::after_millis(100).await;
            }
            let took = start.elapsed().as_secs();
            assert!((30..=36).contains(&took), "{took}");
        });
        let others = async {
            Timer::after_secs(20).await;
            assert!(!known.visit(air, 2).await);
            Timer::after_secs(15).await;
            assert!(known.visit(air, 2).await);
            assert!(new.visit(air, 2).await);
        };
        join(stopped, others).await;
        let saw = world.saw();
        assert!(saw.contains(&Known(0)) && saw.contains(&Paired), "{saw:?}");
    })
    .await;
}

async fn the_radio_does_not_wait_for_flash() {
    let (person, other) = (Person::new(1), Person::new(2));
    device(Disk::new(), air(false), async |world| {
        world.button();
        let air = world.air;
        person
            .meet(air, 1, async |connection| {
                assert!(person.secure(connection).await);
                let answers = async |_: &PhoneConnection<'_>| {
                    assert!(reads_open(air, 2).await);
                };
                other.meet(air, 2, answers).await;
                // Until it is stored, nobody has said that the phone is remembered.
                assert_eq!(world.saw(), [Paired]);
                Timer::after_millis(2 * STORING_MS).await;
                assert_eq!(world.saw(), [Stored]);
            })
            .await;
    })
    .await;
}

/// The host gives the subscriptions of a known phone to everyone with its address, so each connection starts
/// without any.
async fn subscriptions() {
    let known = Person::new(1);
    let disk = knows(&known, false).await;
    device(disk, air(false), async |world| {
        let air = world.air;
        let subscribed = |world: &World| world.saw_all().contains(&Subscribed(true));
        known
            .meet(air, 1, async |connection| {
                assert!(known.secure(connection).await);
                assert!(!subscribed(world));
                // The value, and right behind it the place for its subscription.
                let answer = ask(air, 1, &[8, 1, 0, 0xFF, 0xFF, 0x19, 0x2A]).await;
                let at = answer[2] + 1;
                assert_eq!(ask(air, 1, &[0x12, at, 0, 1, 0]).await, [0x13]);
                let key = known.key.borrow().as_ref().unwrap().ltk.to_le_bytes();
                air.encrypt(1, key);
                Timer::after_millis(5).await;
                assert!(subscribed(world));
            })
            .await;
        for person in [&known, &Person::new(1)] {
            person
                .meet(air, 1, async |connection| {
                    world.button();
                    person.secure(connection).await;
                    let saw = world.saw_all();
                    assert!(saw.contains(&Subscribed(false)), "{saw:?}");
                    assert!(!saw.contains(&Subscribed(true)));
                    assert!(air.values(1).iter().all(|m| m[0] != 0x1B && VALUES == 4));
                })
                .await;
        }
    })
    .await;
}

type Step<'a> = &'a dyn Fn(&mut Disk) -> bool;

/// Holds the same, but so many old records that this step has to erase some.
fn full_flash(disk: &Disk, step: Step) -> Disk {
    let mut disk = disk.restart();
    let erases = |disk: &Disk| disk.flash.erases.iter().sum::<u32>();
    loop {
        let mut next = disk.restart();
        let before = erases(&next);
        assert!(step(&mut next));
        if erases(&next) > before {
            return disk;
        }
        disk.change_setting();
    }
}

/// The power goes at every write and erase, while a phone is stored and while one is removed. After the
/// restart, phones really connect.
async fn power_cuts() {
    let (owner, other) = (Person::new(1), Person::new(2));
    let one = knows(&owner, false).await;
    let new_key = RefCell::new(None);
    let both = device(one.restart(), air(false), async |world| {
        world.button();
        assert!(other.visit(world.air, 1).await);
        Timer::after_millis(2 * STORING_MS).await;
        new_key.replace(world.with_disk(|disk| disk.keys()[1].clone()));
    })
    .await;
    let key = new_key.take().unwrap();
    let damages = [
        Damage::Nothing,
        Damage::Half,
        Damage::Scrambled(1),
        Damage::Nearly(2),
        Damage::Barely(3),
        Damage::All,
    ];
    let stores: Step = &|disk| disk.remember(2, &key);
    let removes: Step = &|disk| disk.forget_others(1);
    for (before, step, after) in [(&one, stores, true), (&both, removes, false)] {
        let before = full_flash(before, step);
        let mut disk = before.restart();
        let start = disk.flash.operations;
        assert!(step(&mut disk));
        let operations = disk.flash.operations - start;
        let mut seen = [false; 2];
        for cut in 0..operations {
            for damage in damages {
                let mut disk = before.restart();
                disk.flash.left = Some((cut, damage));
                let was_told = step(&mut disk);
                let disk = disk.restart();
                device(disk, air(false), async |world| {
                    let is_known = other.visit(world.air, 1).await;
                    // Either the old or the new, and the new if anyone was told so.
                    assert!(!was_told || is_known == after, "{cut} {damage:?}");
                    let saw = world.saw();
                    assert_eq!(saw, if is_known { vec![Known(1)] } else { vec![] });
                    seen[usize::from(is_known)] = true;
                    assert!(owner.visit(world.air, 1).await);
                    assert_eq!(world.saw(), [Known(0)]);
                    assert!(!Person::new(3).visit(world.air, 1).await);
                })
                .await;
            }
        }
        assert_eq!(seen, [true; 2]);
    }
}
