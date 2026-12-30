//! What two phones and one device do together.

use auris::{
    connect::{
        Ended::{self, *},
        News::{self, *},
        Refusal, Stage,
        protocol::auris::{Reason, Role::*},
    },
    embassy_futures::{
        join::join,
        select::{Either, select},
    },
    embassy_time::{Instant, Timer},
};

use std::{cell::Cell, sync::atomic::Ordering::SeqCst};

use auris_phone::{Link, Value};

use super::{
    air::VALUES,
    device::{
        DEVICE_ID, FLASH_US, LATE_US, PIECE_US, READING, World, device, fresh, pause, updated,
    },
    person::Person,
    phone::{App, No, REPLY, TELEMETRY, User, no},
};

const GROWN: (u8, u8, &[u8]) = (0x40, 3, &[1]);
/// Only the owner may use this command of the product.
const NOTHING: (u8, u8, &[u8]) = (0x40, 5, &[]);
const SET_NAME: (u8, u8, &[u8]) = (1, 3, &[4, b'L', b'a', b'm', b'p']);
const FORGET_OTHERS: (u8, u8, &[u8]) = (1, 4, &[]);
const ALLOWED: u8 = Reason::NotNow as u8;
const NOT_ALLOWED: u8 = Reason::NotAllowed as u8;
const NOT_PROVED: u8 = Reason::NotProved as u8;

fn left(ended: &[Ended]) -> bool {
    ended.iter().all(|ended| matches!(ended, Disconnected(_)))
}

async fn ask(app: &App<'_>, (group, kind, fields): (u8, u8, &[u8])) -> u8 {
    app.asks(group, kind, fields).await.unwrap()
}

/// The first two phones, with the label code. They are not connected afterwards.
async fn owner_and_user(world: &World<'_>) -> (User, User) {
    let (owner, user) = (User::new(1), User::new(2));
    world.button().await;
    assert_eq!(owner.pair(world, 1).await, Ok(Owner));
    world.button().await;
    assert_eq!(user.pair(world, 2).await, Ok(role_user()));
    world.news();
    world.did();
    world.ended();
    (owner, user)
}

fn role_user() -> auris::connect::protocol::auris::Role {
    auris::connect::protocol::auris::Role::User
}

pub async fn run() {
    pair_become_the_owner_and_come_back().await;
    the_smallest_messages_have_room_for_the_proof().await;
    a_user_may_not_do_what_only_the_owner_may().await;
    nobody_is_in_without_a_proof().await;
    wrong_codes_and_wrong_keys().await;
    the_place_of_the_owner().await;
    the_address_of_another_phone().await;
    a_phone_that_forgot_the_device_in_bluetooth().await;
    a_place_that_another_phone_took().await;
    the_owner_removes_the_others().await;
    factory_reset().await;
    another_phone_goes_on_during_the_calculation().await;
    only_one_proof_at_a_time().await;
    readings_are_sealed_too().await;
    what_is_not_sealed_ends_the_connection().await;
    silent_phones().await;
    the_time_ends_while_the_door_stores_the_phone().await;
    questions_do_not_make_more_time().await;
    a_stranger_cannot_stop_a_pairing_with_questions().await;
    a_share_that_came_too_late_still_gets_an_answer().await;
    several_requests_over_a_slow_radio().await;
    a_removed_phone_whose_session_waits_for_the_radio().await;
    known_phones_hear_of_a_new_layout().await;
}

/// The first phone confirms the code just before its 60 seconds are over. Either it is in, or it is not stored.
async fn the_time_ends_while_the_door_stores_the_phone() {
    let mut in_late = 0;
    for start_ms in (59_100..59_600).step_by(10) {
        let owner = User::new(1);
        FLASH_US.store(5_000, SeqCst);
        let work = async |world: &World<'_>| {
            world.button().await;
            let done = owner.meet(world, 1, async |app| {
                app.start().await.unwrap();
                let start = Instant::now();
                // The person looks for the label, and presses the button once more.
                pause(50_000).await;
                world.button().await;
                pause(start_ms - start.elapsed().as_millis()).await;
                let done = app.label_code().await;
                (done, start.elapsed().as_millis())
            });
            let (done, took) = done.await;
            let news = world.news();
            match done {
                Ok(role) => {
                    assert_eq!((role, news), (Owner, vec![Paired(Owner)]));
                    in_late += usize::from(took > 60_000);
                }
                Err(no) => {
                    assert_eq!((no, news), (No::Silent, vec![]), "{start_ms}");
                    assert_eq!(world.ended(), [TooSlow(Stage::Proof)]);
                }
            }
        };
        let disk = fresh(work).await;
        FLASH_US.store(0, SeqCst);
        assert_eq!(disk.phones().len(), owner.kept.borrow().iter().len());
    }
    assert!(in_late > 0, "it never came to that");
}

/// The limit waits for the door, but a phone that asks again and again has to go all the same.
async fn questions_do_not_make_more_time() {
    fresh(async |world| {
        let user = User::new(1);
        world.button().await;
        let done = user.meet(world, 1, async |app| {
            app.start().await.unwrap();
            let start = Instant::now();
            loop {
                match app.prove(&[0]).await {
                    Err(No::Silent) => break,
                    Ok(_) | Err(No::Refused(..)) => {}
                    Err(No::Wrong) => panic!("a wrong answer"),
                }
            }
            let took = start.elapsed().as_millis();
            assert!((59_900..60_200).contains(&took), "{took} ms");
            // Its last question came at the last moment, and the answer to the share would come much later.
            assert_eq!(world.ended(), [TooSlow(Stage::Proof)]);
        });
        done.await;
        user.forget_bluetooth();
        world.button().await;
        let done = user.meet(world, 1, async |app| {
            app.start().await.unwrap();
            let start = Instant::now();
            pause(59_000).await;
            world.button().await;
            let mut knows = app.knows.borrow().clone();
            knows.cost_and_salt = app.prove(&[0]).await.unwrap()[1..].into();
            pause(900 - (start.elapsed().as_millis() - 59_000)).await;
            assert_eq!(app.prove(&knows.share(9)).await, Err(No::Silent));
            let took = start.elapsed().as_millis();
            assert!((60_000..61_000).contains(&took), "{took} ms");
            assert_eq!(world.ended(), [TooSlow(Stage::Proof)]);
        });
        done.await;
    })
    .await;
}

/// He repeats the first part of a proof, which counts as no try.
async fn a_stranger_cannot_stop_a_pairing_with_questions() {
    fresh(async |world| {
        for side in [1, 2] {
            world.button().await;
            let stranger = User::new(9);
            let done = stranger.meet(world, side, async |app| {
                app.start().await.unwrap();
                let asked = Cell::new(0);
                let floods = async {
                    loop {
                        let _ = app.prove(&[0]).await;
                        asked.set(asked.get() + 1);
                    }
                };
                let new = User::new(side as u8);
                world.button().await;
                let pairs = async { new.pair(world, 3 - side).await };
                let Either::First(done) = select(pairs, floods).await;
                let role = if side == 1 { Owner } else { role_user() };
                assert_eq!(done, Ok(role));
                assert!(asked.get() > 5, "{}", asked.get());
            });
            done.await;
        }
    })
    .await;
}

/// The door had no time for 11 seconds in the middle of a calculation. Then another phone sends its share before the
/// first one has heard that its time is over.
async fn a_share_that_came_too_late_still_gets_an_answer() {
    fresh(async |world| {
        world.button().await;
        let (one, two) = (User::new(1), User::new(2));
        let done = one.meet(world, 1, async |first| {
            first.start().await.unwrap();
            let mut knows = first.knows.borrow().clone();
            knows.cost_and_salt = first.prove(&[0]).await.unwrap()[1..].into();
            let cost_and_salt = knows.cost_and_salt.clone();
            let done = two.meet(world, 2, async |second| {
                second.start().await.unwrap();
                first.patience_ms.set(20_000);
                second.patience_ms.set(20_000);
                let share = knows.share(9);
                let asks = async {
                    // After the first piece, so that a question comes next.
                    pause(100).await;
                    LATE_US.store(11_000_000, SeqCst);
                    pause(200).await;
                    let mut knows = second.knows.borrow().clone();
                    knows.cost_and_salt = cost_and_salt.clone();
                    second.prove(&knows.share(11)).await
                };
                let (first, second) = join(first.prove(&share), asks).await;
                assert_eq!(first, Err(No::Refused(NOT_PROVED, 0)));
                assert_eq!(second.unwrap().len(), 114);
            });
            done.await;
        });
        done.await;
    })
    .await;
}

/// The controller has no place for a packet now and then, just when the door answers and more requests are there. The app
/// gets every answer, in the order in which they were sealed.
async fn several_requests_over_a_slow_radio() {
    fresh(async |world| {
        let (owner, _) = owner_and_user(world).await;
        let done = owner.meet(world, 1, async |app| {
            app.start_with(40).await.unwrap();
            assert_eq!(app.phone_key().await, Ok(Owner));
            pause(200).await;
            for round in 0..150 {
                app.air.sides[0].takes_us.set(400 + 100 * (round % 27));
                // The door works on the first name for a while, and answers the second one in the middle of the rest.
                assert_eq!(ask(app, SET_NAME).await, 0);
                let mut open = vec![app.throw(1, 3, SET_NAME.2).unwrap()];
                pause(78 + round % 13).await;
                for n in 0..3 {
                    open.push(match (round + n) % 2 {
                        0 => app.throw(1, 2, &[]).unwrap(),
                        // The session refuses this one by itself.
                        _ => app.throw(1, 1, &[1, 0, 0]).unwrap(),
                    });
                }
                while !open.is_empty() {
                    let answer = app.message().await;
                    let answer = answer.unwrap_or_else(|no| panic!("{round}: {no:?} {open:?}"));
                    let number = u16::from_le_bytes([answer[2], answer[3]]);
                    let at = open.iter().position(|open| *open == number);
                    open.remove(at.expect("it has asked that"));
                }
            }
            app.air.sides[0].takes_us.set(0);
        });
        done.await;
        assert!(left(&world.ended()));
    })
    .await;
}

/// The controller has no place for the packets of the removed phone, so its session waits for that. It ends all the same.
async fn a_removed_phone_whose_session_waits_for_the_radio() {
    fresh(async |world| {
        let (owner, user) = owner_and_user(world).await;
        world.only_waits.set(true);
        let done = user.meet(world, 1, async |other| {
            other.start().await.unwrap();
            assert_eq!(other.phone_key().await, Ok(role_user()));
            let done = owner.meet(world, 2, async |app| {
                app.start().await.unwrap();
                assert_eq!(app.phone_key().await, Ok(Owner));
                pause(200).await;
                // The door has something else to do before it removes the user.
                assert_eq!(ask(app, SET_NAME).await, 0);
                let (group, kind, _) = FORGET_OTHERS;
                app.throw(group, kind, &[]).unwrap();
                pause(50).await;
                app.air.sides[0].takes_us.set(3_000_000);
                for _ in 0..2 {
                    other.throw(0x40, 3, &[1]).unwrap();
                }
                pause(30).await;
                assert_eq!(world.ended(), []);
                pause(100).await;
                assert_eq!(world.ended(), [Removed]);
                app.air.sides[0].takes_us.set(0);
                assert_eq!(app.message().await.unwrap()[1], 0x84);
            });
            done.await;
        });
        done.await;
    })
    .await;
}

async fn pair_become_the_owner_and_come_back() {
    let owner = User::new(1);
    let disk = fresh(async |world| {
        // Nobody has pressed the button, so Bluetooth does not pair either.
        assert_eq!(owner.pair(world, 1).await, Err(No::Silent));
        assert_eq!(world.news(), []);
        world.button().await;
        let done = owner.meet(world, 1, async |app| {
            app.start().await.unwrap();
            assert_eq!(app.remembered.get(), 0);
            assert_eq!(app.label_code().await, Ok(Owner));
            assert_eq!(ask(app, GROWN).await, ALLOWED);
            assert_eq!(ask(app, NOTHING).await, ALLOWED);
            assert_eq!(world.name(), "");
            assert_eq!(ask(app, SET_NAME).await, 0);
            assert_eq!(world.name(), "Lamp");
            // It is over. A second proof in the same connection changes nothing.
            let again = app.prove(&[0]).await;
            assert_eq!(again, Err(No::Refused(Reason::NotNow as u8, 0)));
            assert_eq!(ask(app, GROWN).await, ALLOWED);
        });
        done.await;
        assert_eq!(world.news(), [Paired(Owner), Renamed]);
        let did = [
            (Owner, "device"),
            (Owner, "grown"),
            (Owner, "nothing"),
            (Owner, "grown"),
        ];
        assert_eq!(world.did(), did);
        for _ in 0..3 {
            assert_eq!(owner.come_back(world, 2).await, Ok(Owner));
            assert_eq!(world.news(), [CameBack(Owner)]);
        }
        assert!(left(&world.ended()));
    })
    .await;
    // The power was off.
    let work = async |world: &World<'_>| {
        pause(10).await;
        assert_eq!(world.name(), "Lamp");
        for mtu in [23, 100, 247] {
            let done = owner.meet(world, 1, async |app| {
                app.start_with(mtu).await.unwrap();
                assert_eq!(app.remembered.get(), 2, "Welcome says who it was");
                assert_eq!(app.phone_key().await, Ok(Owner));
                app.get_device().await.unwrap();
            });
            done.await;
        }
    };
    assert!(device(disk, super::device::air(), work).await.1);
}

/// An app that takes only 128 bytes at once, over the smallest, a usual and the largest packets.
async fn the_smallest_messages_have_room_for_the_proof() {
    for (mtu, frames) in [(23, 7), (185, 1), (247, 1)] {
        fresh(async |world| {
            world.button().await;
            let owner = User::new(1);
            let done = owner.meet(world, 1, async |app| {
                app.largest.set(128);
                app.start_with(mtu).await.unwrap();
                let before = app.seen.borrow().len();
                // It is no good, and gets an answer all the same.
                assert_eq!(app.prove(&[1]).await.unwrap().len(), 114);
                // One frame from the app, and the rest from the device.
                assert_eq!(app.seen.borrow().len() - before - 1, frames, "{mtu}");
                assert_eq!(app.prove(&[2; 33]).await, Err(No::Refused(NOT_PROVED, 0)));
                assert_eq!(app.label_code().await, Ok(Owner));
            });
            done.await;
            assert_eq!(owner.come_back(world, 1).await, Ok(Owner));
        })
        .await;
    }
}

async fn a_user_may_not_do_what_only_the_owner_may() {
    fresh(async |world| {
        let (owner, user) = owner_and_user(world).await;
        // Right after the label code, and as a phone that comes back.
        for fresh in [true, false] {
            if fresh {
                user.forget_app();
                world.button().await;
            }
            let done = user.meet(world, 1, async |app| {
                app.start().await.unwrap();
                let role = match fresh {
                    true => app.label_code().await,
                    false => app.phone_key().await,
                };
                assert_eq!(role, Ok(role_user()));
                for question in [NOTHING, SET_NAME, FORGET_OTHERS] {
                    assert_eq!(ask(app, question).await, NOT_ALLOWED, "{question:?}");
                }
                assert_eq!(ask(app, GROWN).await, ALLOWED);
            });
            done.await;
            let did = world.did();
            assert_eq!(did.last(), Some(&(role_user(), "grown")));
            assert!(did.iter().all(|(role, _)| *role == role_user()));
            assert!(!did.iter().any(|(_, what)| *what == "nothing"));
        }
        assert_eq!(world.name(), "");
        assert_eq!(owner.come_back(world, 1).await, Ok(Owner));
    })
    .await;
}

async fn nobody_is_in_without_a_proof() {
    fresh(async |world| {
        world.button().await;
        let stranger = User::new(3);
        let done = stranger.meet(world, 1, async |app| {
            app.start().await.unwrap();
            for question in [(1, 2, &[][..]), GROWN, NOTHING, SET_NAME, FORGET_OTHERS] {
                assert_eq!(ask(app, question).await, NOT_PROVED, "{question:?}");
            }
            // The last parts first, parts that do not exist, and parts that are too long.
            let wrong: [&[u8]; 9] = [
                &[],
                &[2],
                &[2; 33],
                &[0x11; 33],
                &[3; 66],
                &[0, 0],
                &[1; 67],
                &[0x10; 48],
                &[0x10; 256],
            ];
            for proof in wrong {
                let got = app.prove(proof).await;
                assert_eq!(got, Err(No::Refused(NOT_PROVED, 0)), "{proof:?}");
            }
            assert_eq!(ask(app, GROWN).await, NOT_PROVED);
        });
        done.await;
        assert_eq!(world.did(), []);
        // It does not want to be remembered, so it could never come back.
        let shy = User::new(4);
        shy.person.wants_to_be_known.set(false);
        world.button().await;
        // It hears that before the person types.
        let done = shy.meet(world, 1, async |app| {
            app.start().await.unwrap();
            let first = app.prove(&[0]).await;
            assert_eq!(first, Err(No::Refused(Reason::NotAllowed as u8, 0)));
        });
        done.await;
        assert_eq!(shy.pair(world, 1).await, no(Reason::NotAllowed));
    })
    .await;
}

async fn wrong_codes_and_wrong_keys() {
    let disk = fresh(async |world| {
        let user = User::new(5);
        world.button().await;
        world.news();
        let done = user.meet(world, 1, async |app| {
            app.start().await.unwrap();
            for try_number in 0..3 {
                // The device shows a proof of its own, and the app sees that the code is wrong. An attacker goes on.
                let wrong = app.label_code_with(|knows| knows.w0[31] ^= 1).await;
                assert_eq!(wrong, Err(No::Wrong), "try {try_number}");
                assert!(user.maybe.borrow().is_empty());
                let last = app.prove(&[2; 33]).await;
                assert_eq!(last, Err(No::Refused(NOT_PROVED, 0)));
            }
            // Three for each press of the button.
            assert_eq!(app.label_code().await, no(Reason::Closed));
        });
        done.await;
        let wrong = Refused(Refusal::NotProved);
        let closed = Refused(Refusal::Closed);
        assert_eq!(world.news(), [wrong, wrong, wrong, closed]);
        assert_eq!(world.did(), []);
        // Bluetooth is closed as well.
        user.forget_bluetooth();
        assert_eq!(user.pair(world, 1).await, Err(No::Silent));
        world.button().await;
        assert_eq!(user.pair(world, 1).await, Ok(Owner));
        world.news();

        // Somebody else's key, and one proof for each connection.
        let done = user.meet(world, 1, async |app| {
            app.start().await.unwrap();
            let mut kept = user.kept.borrow().clone().unwrap();
            kept.key[0] ^= 1;
            assert_eq!(app.phone_key_of(&kept).await, no(Reason::NotProved));
            assert_eq!(app.phone_key().await, no(Reason::NotProved));
        });
        done.await;
        assert_eq!(user.come_back(world, 1).await, Ok(Owner));
    })
    .await;
    assert_eq!(disk.phones().len(), 1);
}

async fn the_place_of_the_owner() {
    fresh(async |world| {
        let (owner, _user) = owner_and_user(world).await;
        let owners_place = no(Reason::OwnersPlace);
        for full in [false, true] {
            if full {
                for number in [3, 4] {
                    world.button().await;
                    let new = User::new(number);
                    assert_eq!(new.pair(world, 1).await, Ok(role_user()));
                }
                // Somebody new hears that there is no room.
                world.button().await;
                let new = User::new(6);
                assert_eq!(new.pair(world, 1).await, no(Reason::NotAllowed));
            }
            // The app of the owner was installed again, and lost the phone key. Bluetooth still knows the phone.
            let kept = owner.kept.take();
            world.button().await;
            assert_eq!(owner.pair(world, 1).await, owners_place, "{full}");
            // Bluetooth has forgotten the device too, so only the address is the same.
            let key = owner.person.key.take();
            world.button().await;
            assert_eq!(owner.pair(world, 1).await, owners_place, "{full}");
            // With the key, everything is as before.
            owner.kept.replace(kept);
            owner.person.key.replace(key);
            assert_eq!(owner.come_back(world, 1).await, Ok(Owner), "{full}");
        }
    })
    .await;
}

async fn the_address_of_another_phone() {
    fresh(async |world| {
        let (_, user) = owner_and_user(world).await;
        let mut thief = User::new(7);
        thief.person = Person::new(7);
        thief.person.own = user.person.own;
        world.button().await;
        assert_eq!(thief.pair(world, 1).await, no(Reason::NotAllowed));
        assert_eq!(world.news(), [Refused(Refusal::NotAllowed)]);
        assert_eq!(user.come_back(world, 1).await, Ok(role_user()));
        // A known phone cannot have it either. It is in, but its new Bluetooth keys are not kept.
        thief.person.own = [7, 0xB0, 0xB1, 0xB2, 0xB3, 0xB4];
        thief.forget_bluetooth();
        world.button().await;
        assert_eq!(thief.pair(world, 1).await, Ok(role_user()));
        thief.person.own = user.person.own;
        thief.forget_bluetooth();
        world.button().await;
        world.news();
        assert_eq!(thief.come_back(world, 1).await, Ok(role_user()));
        let without = CameBackWithoutKeys(role_user(), Refusal::NotAllowed);
        assert_eq!(world.news(), [without]);
        assert_eq!(user.come_back(world, 1).await, Ok(role_user()));
        assert!(left(&world.ended()));
    })
    .await;
}

async fn a_phone_that_forgot_the_device_in_bluetooth() {
    let users = [User::new(1), User::new(2)];
    let disk = fresh(async |world| {
        for user in &users {
            world.button().await;
            user.pair(world, 1).await.unwrap();
        }
        for (user, role) in users.iter().zip([Owner, role_user()]) {
            user.forget_bluetooth();
            assert_eq!(user.come_back(world, 1).await, Err(No::Silent));
            world.button().await;
            world.news();
            assert_eq!(user.come_back(world, 1).await, Ok(role));
            assert_eq!(world.news(), [CameBack(role)]);
            // It was told that its new key is kept, and that is so. It needs no button.
            assert!(user.person.key.borrow().is_some());
            pause(61_000).await;
            assert_eq!(user.come_back(world, 2).await, Ok(role));
        }
    })
    .await;
    assert_eq!(disk.phones().len(), 2);
    let work = async |world: &World<'_>| {
        assert_eq!(users[0].come_back(world, 1).await, Ok(Owner));
        assert_eq!(users[1].come_back(world, 1).await, Ok(role_user()));
    };
    assert!(device(disk, super::device::air(), work).await.1);
}

/// A person has two phones, and copied what the app keeps from the first one to the second one. So both are the same user.
/// Then the app of the first one is installed again, and takes the place with the label code. The second one is still
/// connected, and has to go. (Bluetooth itself lets the same phone in only once at a time.)
async fn a_place_that_another_phone_took() {
    let disk = fresh(async |world| {
        let (owner, user) = owner_and_user(world).await;
        let copy = User::new(8);
        copy.kept.replace(user.kept.borrow().clone());
        copy.person.wants_to_be_known.set(false);
        user.forget_app();
        world.button().await;
        let done = copy.meet(world, 1, async |old| {
            old.start().await.unwrap();
            assert_eq!(old.phone_key().await, Ok(role_user()));
            assert_eq!(ask(old, GROWN).await, ALLOWED);
            let done = user.meet(world, 2, async |new| {
                new.start().await.unwrap();
                assert_eq!(new.label_code().await, Ok(role_user()));
                // By now, the older one is gone.
                assert!(!old.is_connected());
                assert_eq!(world.ended(), [Removed]);
                assert_eq!(ask(new, GROWN).await, ALLOWED);
            });
            done.await;
        });
        done.await;
        world.button().await;
        assert_eq!(copy.come_back(world, 1).await, no(Reason::NotProved));
        assert_eq!(user.come_back(world, 1).await, Ok(role_user()));
        assert_eq!(owner.come_back(world, 1).await, Ok(Owner));
    })
    .await;
    assert_eq!(disk.phones().len(), 2);
}

async fn the_owner_removes_the_others() {
    let disk = fresh(async |world| {
        let (owner, user) = owner_and_user(world).await;
        let done = user.meet(world, 1, async |other| {
            other.start().await.unwrap();
            assert_eq!(other.phone_key().await, Ok(role_user()));
            let done = owner.meet(world, 2, async |app| {
                app.start().await.unwrap();
                assert_eq!(app.phone_key().await, Ok(Owner));
                // The program is slow to end the connection of the other phone.
                world.sleeps_for_users.set(true);
                Timer::after_millis(50).await;
                let wakes = async {
                    Timer::after_millis(300).await;
                    world.sleeps_for_users.set(false);
                };
                let asks = async {
                    app.send(&[1, 4, 50, 0]).await.unwrap();
                    // The door does one thing for each phone, and the next one has to wait.
                    app.send(&[1, 3, 51, 0, 1, b'x']).await.unwrap();
                    let no = app.message().await.unwrap();
                    assert_eq!(no[..5], [1, 255, 51, 0, Reason::Busy as u8]);
                    let done = app.message().await.unwrap();
                    assert_eq!((done[0], &done[2..]), (1, &[50, 0][..]));
                    assert!(!world.sleeps_for_users.get(), "the answer came too early");
                };
                join(wakes, asks).await;
                // The answer comes last.
                assert!(!other.is_connected());
                assert_eq!(world.ended(), [Removed]);
                assert_eq!(ask(app, NOTHING).await, ALLOWED);
            });
            done.await;
            assert_eq!(other.ask(0x40, 3, &[1]).await, Err(No::Silent));
        });
        done.await;
        world.did();
        // Its Bluetooth key is gone too.
        assert_eq!(user.come_back(world, 1).await, Err(No::Silent));
        assert_eq!(owner.come_back(world, 1).await, Ok(Owner));
        user.forget_bluetooth();
        user.forget_app();
        world.button().await;
        assert_eq!(user.pair(world, 2).await, Ok(role_user()));
    })
    .await;
    assert_eq!(disk.phones().len(), 2);
}

async fn factory_reset() {
    fresh(async |world| {
        let (owner, user) = owner_and_user(world).await;
        let done = user.meet(world, 1, async |one| {
            one.start().await.unwrap();
            assert_eq!(one.phone_key().await, Ok(role_user()));
            let done = owner.meet(world, 2, async |two| {
                two.start().await.unwrap();
                assert_eq!(two.phone_key().await, Ok(Owner));
                assert_eq!(ask(two, SET_NAME).await, 0);
                world.factory_reset().await;
                assert!(!one.is_connected() && !two.is_connected());
            });
            done.await;
        });
        done.await;
        assert_eq!(world.ended(), [Removed, Removed]);
        assert_eq!(world.name(), "");
        // Whoever comes first now is the owner.
        user.forget_app();
        user.forget_bluetooth();
        assert_eq!(owner.come_back(world, 1).await, Err(No::Silent));
        world.button().await;
        assert_eq!(user.pair(world, 1).await, Ok(Owner));
    })
    .await;
}

async fn another_phone_goes_on_during_the_calculation() {
    fresh(async |world| {
        let (owner, _) = owner_and_user(world).await;
        let done = owner.meet(world, 1, async |app| {
            app.start().await.unwrap();
            assert_eq!(app.phone_key().await, Ok(Owner));
            world.button().await;
            app.longest_wait.set(0);
            let new = User::new(3);
            let mut asked = 0;
            let others = async {
                loop {
                    assert_eq!(ask(app, GROWN).await, ALLOWED);
                    asked += 1;
                    Timer::after_millis(5).await;
                }
            };
            let start = Instant::now();
            let pair = async { assert_eq!(new.pair(world, 2).await, Ok(role_user())) };
            select(pair, others).await;
            let took = start.elapsed().as_millis();
            // Three pieces of the calculation alone take longer than this.
            assert!(3 * PIECE_US / 1000 > 200 && took > 500, "{took} ms");
            assert!(asked > 50, "{asked}");
            let longest = app.longest_wait.get();
            assert!(longest < 10, "an answer took {longest} ms");
        });
        done.await;

        // A known phone also proves itself meanwhile. It waits for one piece at a time.
        world.button().await;
        let new = User::new(4);
        let known = async {
            pause(250).await;
            let start = Instant::now();
            assert_eq!(owner.come_back(world, 1).await, Ok(Owner));
            assert!(start.elapsed().as_millis() < 1_000);
        };
        let (paired, ()) = join(new.pair(world, 2), known).await;
        assert_eq!(paired, Ok(role_user()));
    })
    .await;
}

async fn only_one_proof_at_a_time() {
    fresh(async |world| {
        world.button().await;
        let (one, two) = (User::new(1), User::new(2));
        let done = one.meet(world, 1, async |first| {
            first.start().await.unwrap();
            let proof = first.prove(&[0]).await.unwrap();
            assert_eq!(proof.len(), 20);
            let knows = super::label::Knows {
                cost_and_salt: proof[1..].into(),
                ..super::label::knows()
            };
            let answer = first.prove(&knows.share(9)).await.unwrap();
            assert_eq!(answer.len(), 114);
            assert_eq!(answer[98..], DEVICE_ID);
            let done = two.meet(world, 2, async |second| {
                second.start().await.unwrap();
                let Err(No::Refused(reason, wait)) = second.label_code().await else {
                    panic!("two at once");
                };
                assert_eq!(reason, Reason::Busy as u8);
                assert!((1..=10_000).contains(&wait), "{wait}");
                // The first one falls silent, and its time runs out.
                pause(wait.into()).await;
                assert_eq!(second.label_code().await, Ok(Owner));
            });
            done.await;
            assert_eq!(first.prove(&[2; 33]).await, Err(No::Refused(NOT_PROVED, 0)));
        });
        done.await;
        // One that goes away in the middle keeps nobody out.
        world.button().await;
        let third = User::new(3);
        let done = third.meet(world, 1, async |app| {
            app.start().await.unwrap();
            let knows = super::label::Knows {
                cost_and_salt: app.prove(&[0]).await.unwrap()[1..].into(),
                ..super::label::knows()
            };
            app.breaks_after.set(Some(app.packets.get() + 1));
            assert_eq!(app.prove(&knows.share(9)).await, Err(No::Silent));
        });
        done.await;
        assert_eq!(User::new(4).pair(world, 1).await, Ok(role_user()));
    })
    .await;
}

async fn readings_are_sealed_too() {
    fresh(async |world| {
        let (owner, _) = owner_and_user(world).await;
        world.reads.set(true);
        let done = owner.meet(world, 1, async |app| {
            app.start().await.unwrap();
            app.subscribe(TELEMETRY, true).await.unwrap();
            pause(100).await;
            assert_eq!(app.phone_key().await, Ok(Owner));
            for round in 0..5 {
                for _ in 0..3 {
                    let reading = app.message_on(Value::Telemetry).await;
                    assert_eq!(reading.unwrap()[4], READING, "{round}");
                }
                // The person looks at something else. No reading is lost for the count.
                app.subscribe(TELEMETRY, false).await.unwrap();
                pause(100 + 7 * round).await;
                assert_eq!(ask(app, GROWN).await, ALLOWED);
                app.subscribe(TELEMETRY, true).await.unwrap();
            }
            // Nothing of it is readable on the way.
            let seen = app.seen.borrow();
            let sealed = seen.iter().filter(|m| m[..2] == [0x1B, TELEMETRY]);
            let sealed: Vec<_> = sealed.collect();
            assert!(sealed.len() > 10);
            assert!(
                sealed
                    .iter()
                    .all(|m| m[3] == 0xC0 && !m[6..].ends_with(&[READING]))
            );
        });
        done.await;
        assert!(left(&world.ended()));
    })
    .await;
}

async fn what_is_not_sealed_ends_the_connection() {
    let grown = [0x80, 5, 0, 0x40, 3, 9, 0, 1];
    let wrong: [&[u8]; 6] = [
        &grown,
        // Part of a message, nothing, and a frame that belongs to no message.
        &[0x80, 9, 0, 1],
        &[],
        &[1, 2, 3],
        &[0xC0, 5, 0, 0x40, 3, 9, 0, 1],
        &[
            0xC0, 25, 0, 2, 0, 0, 0, 0x40, 3, 9, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0,
        ],
    ];
    fresh(async |world| {
        let (owner, _) = owner_and_user(world).await;
        for frame in wrong {
            let done = owner.meet(world, 1, async |app| {
                app.start().await.unwrap();
                assert_eq!(app.phone_key().await, Ok(Owner));
                app.get_device().await.unwrap();
                world.did();
                // An empty one is written by hand, because the app takes it for a lost one.
                let sent = app.write(frame).await;
                if !frame.is_empty() {
                    assert_eq!(sent, Err(No::Silent), "{frame:?}");
                }
                if frame.is_empty() {
                    return;
                }
                assert!(!app.is_connected());
            });
            done.await;
            assert_eq!(world.did(), [], "{frame:?}");
            let ended = world.ended();
            assert!(ended == [Broken] || frame.is_empty(), "{frame:?} {ended:?}");
        }
        // It stops to listen to the replies while the device looks at its proof. It would not hear `Proved`.
        let done = owner.meet(world, 1, async |app| {
            app.start().await.unwrap();
            let kept = owner.kept.borrow().clone().unwrap();
            let knows = app.knows.borrow().clone();
            let known =
                auris_phone::known::App::new(&kept, &knows.hello, &knows.welcome, [0x77; 32]);
            let answer = app.prove(&known.first_prove()).await.unwrap();
            let sure = known.second_prove(&answer).unwrap();
            app.send(&[&[1, 1, 70, 0, 33, 0], &sure.second_prove[..]].concat())
                .await
                .unwrap();
            // The door still works on something else.
            app.subscribe(REPLY, false).await.unwrap();
            pause(300).await;
            assert!(!app.is_connected());
        });
        done.await;
        assert_eq!(world.ended(), [Broken]);
        // It stops to listen to the replies, and asks. The device could not answer.
        let done = owner.meet(world, 1, async |app| {
            app.start().await.unwrap();
            assert_eq!(app.phone_key().await, Ok(Owner));
            app.subscribe(TELEMETRY - 3, false).await.unwrap();
            app.air.send(
                1,
                super::air::VALUES,
                &[&[0x12, 16, 0][..], &grown].concat(),
            );
            pause(50).await;
            assert_eq!(world.did(), []);
        });
        done.await;
    })
    .await;
}

async fn silent_phones() {
    fresh(async |world| {
        let (owner, _) = owner_and_user(world).await;
        for parts in 0..3 {
            let done = owner.meet(world, 1, async |app| {
                app.start().await.unwrap();
                world.button().await;
                if parts > 0 {
                    // The owner has a place already, and hears that at once.
                    let refused = app.prove(&[0]).await;
                    let reason = Reason::OwnersPlace as u8;
                    assert_eq!(refused, Err(No::Refused(reason, 0)));
                }
                if parts > 1 {
                    let first = [&[0x10][..], &[1; 48]].concat();
                    assert_eq!(app.prove(&first).await.unwrap().len(), 65);
                }
                pause(61_000).await;
                assert!(!app.is_connected());
            });
            done.await;
            assert_eq!(world.ended(), [TooSlow(Stage::Proof)]);
        }
        // After the proof, it may be silent for as long as it wants.
        let done = owner.meet(world, 1, async |app| {
            app.start().await.unwrap();
            assert_eq!(app.phone_key().await, Ok(Owner));
            pause(300_000).await;
            assert_eq!(ask(app, GROWN).await, ALLOWED);
        });
        done.await;
        let _: Vec<News> = world.news();
    })
    .await;
}

/// An update of the program moves values. Bluetooth lets a phone with a stored key keep the old layout until the device
/// tells it otherwise. So each phone that wants to hear of that is told once, as soon as it is surely the same phone.
async fn known_phones_hear_of_a_new_layout() {
    // How often the phone hears of a change before its proof is over, and whether it has subscribed.
    let hears = async |user: &User, world: &World<'_>, side, is_rude| {
        let meet = async |app: &App<'_>| {
            app.is_rude.set(is_rude);
            app.start().await.unwrap();
            app.phone_key().await.unwrap();
            app.get_device().await.unwrap();
            (app.changes.get(), app.has_subscribed_to_changes().await)
        };
        let heard = user.meet(world, side, meet).await;
        assert!(left(&world.ended()));
        heard
    };
    let (owner, user) = (User::new(1), User::new(2));
    let disk = fresh(async |world| {
        // Only the owner wants to hear of it.
        for (side, person) in [(1, &owner), (2, &user)] {
            world.button().await;
            let pair = person.meet(world, side, async |app| {
                if side == 1 {
                    app.subscribe_to_changes(true).await.unwrap();
                }
                app.start().await.unwrap();
                app.label_code().await.unwrap();
                assert_eq!(app.changes.get(), 0);
            });
            pair.await;
        }
        world.ended();
        for _ in 0..2 {
            assert_eq!(hears(&owner, world, 1, false).await, (0, true));
            assert_eq!(hears(&user, world, 2, false).await, (0, false));
        }
    })
    .await;
    let before = disk.sim.operations;
    let (disk, is_done) = updated(disk, super::device::air(), async |world| {
        // Someone with its address, but without its key, hears nothing.
        let stranger = User::new(1);
        let meet = stranger.meet(world, 1, async |app| {
            assert!(!app.is_secure.get());
            app.mtu(247).await.unwrap();
            assert!(!app.has_subscribed_to_changes().await);
            app.changes.get()
        });
        assert_eq!(meet.await, 0);
        world.ended();
        // What it confirms before it was told does not count.
        let early = async {
            while !world.air.sides[1].connected.get() {
                Timer::after_micros(100).await;
            }
            pause(2).await;
            world.air.send(1, VALUES, &[0x1E]);
        };
        let (heard, ()) = join(hears(&owner, world, 1, true), early).await;
        assert_eq!(heard, (1, true));
        // It gets that once in a connection, and again in the next one until it confirms it.
        for _ in 0..2 {
            assert_eq!(hears(&owner, world, 1, true).await, (1, true));
        }
        assert_eq!(hears(&owner, world, 1, false).await, (1, true));
        for _ in 0..2 {
            assert_eq!(hears(&owner, world, 1, false).await, (0, true));
        }
        assert_eq!(hears(&user, world, 2, false).await, (0, false));
    })
    .await;
    assert!(is_done && disk.sim.operations > before);
    // It has also kept that over the restart, and the way back is a change too.
    let (disk, is_done) = updated(disk, super::device::air(), async |world| {
        assert_eq!(hears(&owner, world, 1, false).await, (0, true));
    })
    .await;
    assert!(is_done);
    let (disk, is_done) = device(disk, super::device::air(), async |world| {
        assert_eq!(hears(&owner, world, 1, false).await, (1, true));
        assert_eq!(hears(&owner, world, 1, false).await, (0, true));
        // From here on, it does not want that any more.
        let meet = owner.meet(world, 1, async |app| {
            app.start().await.unwrap();
            app.subscribe_to_changes(false).await.unwrap();
            app.phone_key().await.unwrap();
        });
        meet.await;
    })
    .await;
    assert!(is_done);
    let (disk, is_done) = updated(disk, super::device::air(), async |world| {
        world.ended();
        assert_eq!(hears(&owner, world, 1, false).await, (0, false));
        // The device does not know what this phone has seen. So it is told after it has subscribed again.
        let meet = owner.meet(world, 1, async |app| {
            app.subscribe_to_changes(true).await.unwrap();
            app.start().await.unwrap();
            app.phone_key().await.unwrap();
            app.changes.get()
        });
        assert_eq!(meet.await, 1);
        assert_eq!(hears(&owner, world, 1, false).await, (0, true));
        // The app of the other phone was installed again. It is the same phone, also if it has just subscribed.
        user.forget_app();
        world.button().await;
        let meet = user.meet(world, 2, async |app| {
            app.subscribe_to_changes(true).await.unwrap();
            app.start().await.unwrap();
            app.label_code().await
        });
        assert_eq!(meet.await, Ok(role_user()));
    })
    .await;
    assert!(is_done);
    assert_eq!(disk.phones().len(), 2);
}
