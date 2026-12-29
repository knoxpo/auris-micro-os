//! Somebody between the phone and the device, who passes everything on. Bluetooth does not notice him. He can read the
//! proofs with the ID of the device in the first one, and from then on nothing. Whatever he changes, the connection ends,
//! and nothing of his is done.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use auris::connect::{
    Ended,
    protocol::auris::{Reason, Role},
};

use super::{
    device::{DEVICE_ID, World, fresh},
    person::Person,
    phone::{Between, How, No, REPLY, User, no},
};

/// What he does with one frame.
#[derive(Clone, Copy, Debug)]
enum Does {
    Nothing,
    /// Changes the lowest or the highest bit of this byte, counted from the end if it is negative.
    Changes(i32, u8),
    Loses,
    /// Sends the frame before it once more, instead of it.
    Repeats,
    /// Says that it is not sealed.
    Unseals,
}
use Does::*;

const ALL: [Does; 9] = [
    Changes(0, 0x40),
    Changes(1, 1),
    Changes(3, 1),
    Changes(7, 0x80),
    Changes(-1, 1),
    Changes(-17, 0x80),
    Loses,
    Repeats,
    Unseals,
];

/// The phone proves itself, asks who the device is and gives three commands. He does something with the frame `at`,
/// counted from the first Hello and both ways. Says how it ended, how many frames there were, and
/// whether he changed something.
async fn one(
    world: &World<'_, '_>,
    user: &User,
    at: usize,
    does: Does,
) -> (Result<usize, No>, usize, bool) {
    let frames = Rc::new(RefCell::new((0, Vec::new(), false)));
    let all = frames.clone();
    let relay = move |_: u8, frame: &mut Vec<u8>| {
        let (number, before, changed) = &mut *all.borrow_mut();
        let this = std::mem::replace(before, frame.clone());
        if *number == at {
            match does {
                Nothing => {}
                Changes(byte, bit) => {
                    let length = frame.len() as i32;
                    let byte = if byte < 0 { length + byte } else { byte };
                    frame[byte.clamp(0, length - 1) as usize] ^= bit;
                }
                Loses => frame.clear(),
                Repeats => *frame = this,
                Unseals => frame[0] = 0x80,
            }
            *changed = *frame != *before;
        }
        *number += 1;
    };
    let done = user.meet(world, 1, async |app| {
        app.relay.replace(Some(Box::new(relay)));
        app.patience_ms.set(1_000);
        app.start().await?;
        let role = app.phone_key().await?;
        assert_eq!(role, Role::User);
        for done in 0..3 {
            if done == 1 {
                app.get_device().await?;
            }
            match app.asks(0x40, 3, &[1]).await? {
                reason if reason == Reason::NotNow as u8 => {}
                other => panic!("the reason {other}"),
            }
        }
        Ok(app.seen.borrow().len())
    });
    let result = done.await;
    let (number, _, changed) = *frames.borrow();
    (result, number, changed)
}

/// What he does with the last messages of the label code. The first phone wants to pair.
#[derive(Clone, Copy, Debug)]
enum Last {
    /// Changes this bit of the device ID.
    OtherId(usize),
    LosesConfirm,
    LosesProved,
    /// Sends this in place of `Proved`, not sealed.
    Says(Reason),
    SaysProved,
}
use Last::*;

/// Whatever he does, the first phone gets in as the owner afterwards, and nobody resets the device. The app uses its key if
/// the device has stored the phone, and the label if not.
async fn the_first_phone_gets_in_after(last: Last) {
    let disk = fresh(async |world| {
        let owner = User::new(1);
        let mut number = 0;
        let relay = move |_: u8, frame: &mut Vec<u8>| {
            // Hello, Welcome, and three messages with their answers. The last request has the number 4.
            match (number, last) {
                (5, OtherId(bit)) => {
                    let at = frame.len() - 16 + bit / 8;
                    frame[at] ^= 1 << (bit % 8);
                }
                (6, LosesConfirm) | (7, LosesProved) => frame.clear(),
                (7, Says(reason)) => {
                    assert_eq!(frame[0], 0xC0);
                    *frame = [0x80, 9, 0, 1, 255, 4, 0, reason as u8, 0, 0, 0, 0].into();
                }
                (7, SaysProved) => *frame = [0x80, 5, 0, 1, 0x82, 4, 0, 2].into(),
                _ => {}
            }
            number += 1;
        };
        world.button().await;
        let done = owner.meet(world, 1, async |app| {
            app.relay.replace(Some(Box::new(relay)));
            app.patience_ms.set(2_000);
            app.start().await.unwrap();
            app.label_code().await
        });
        let done = done.await;
        let (expected, keys, how) = match last {
            // It stores nothing, and sends no last message.
            OtherId(_) => (No::Wrong, 0, How::Label(0)),
            LosesConfirm => (No::Silent, 1, How::Label(1)),
            LosesProved => (No::Silent, 1, How::Key),
            Says(reason) => (No::Refused(reason as u8, 0), 1, How::Key),
            SaysProved => (No::Wrong, 1, How::Key),
        };
        assert_eq!(done, Err(expected), "{last:?}");
        assert!(owner.kept.borrow().is_none());
        assert_eq!(owner.maybe.borrow().len(), keys, "{last:?}");
        // The label alone does not help where the device has an owner.
        if how == How::Key {
            world.button().await;
            let refused = Err(No::Refused(Reason::OwnersPlace as u8, 0));
            assert_eq!(owner.pair(world, 1).await, refused);
        }
        assert_eq!(owner.get_in(world, 1).await, (Ok(Role::Owner), how));
        assert_eq!(owner.come_back(world, 1).await, Ok(Role::Owner));
    })
    .await;
    assert_eq!(disk.phones().len(), 1, "{last:?}");
}

/// Loses the frame `at` of each connection, counted from Hello and both ways.
fn loses(at: usize) -> Between {
    Box::new(move || {
        let mut number = 0;
        Box::new(move |_, frame| {
            if number == at {
                frame.clear();
            }
            number += 1;
        })
    })
}

/// The last message of the app with the label code, and `Proved`.
const CONFIRM: usize = 6;
const PROVED: usize = 7;

/// Says `NotProved` in place of the device, to the next `times` proofs with a phone key, but not to that of `spared`. He
/// sees the phone ID, so he can choose. Passes everything else on.
fn refuses_keys(times: usize, spared: Option<[u8; 16]>) -> Between {
    let left = Rc::new(Cell::new(times));
    Box::new(move || {
        let left = left.clone();
        let mut request = None;
        Box::new(move |value, frame| {
            // `Prove` 10 is not sealed, and goes into one frame.
            if value != REPLY {
                let is_key = frame.len() > 26 && frame[3..5] == [1, 1] && frame[9] == 0x10;
                let is_spared = is_key && spared.is_some_and(|id| frame[10..26] == id);
                request = (is_key && !is_spared).then(|| [frame[5], frame[6]]);
            } else if let Some([low, high]) = request.take()
                && left.get() > 0
            {
                left.update(|n| n - 1);
                let reason = Reason::NotProved as u8;
                *frame = [0x80, 9, 0, 1, 255, low, high, reason, 0, 0, 0, 0].into();
            }
        })
    })
}

/// A pairing in which he loses this frame. The app has a new key and does not know whether the device has it too.
async fn breaks_off(world: &World<'_, '_>, user: &User, at: usize) {
    let maybe = user.maybe.borrow().len();
    user.between.replace(Some(loses(at)));
    world.button().await;
    assert_eq!(user.pair(world, 1).await, Err(No::Silent));
    if user.maybe.borrow().len() == maybe {
        // The phone still had Bluetooth keys of a pairing that the device did not store.
        user.forget_bluetooth();
        world.button().await;
        assert_eq!(user.pair(world, 1).await, Err(No::Silent));
    }
    user.between.take();
    assert_eq!(user.maybe.borrow().len(), maybe + 1);
}

/// The IDs of the keys that the app tries now, in this order. One that needed another Bluetooth pairing is there once.
async fn tries(world: &World<'_, '_>, user: &User) -> (Result<Role, No>, How, Vec<[u8; 16]>) {
    user.tried.take();
    let (got, how) = user.get_in(world, 1).await;
    let mut tried = user.tried.take();
    tried.dedup();
    (got, how, tried)
}

/// He keeps the owner from the key, and passes the label on in another Bluetooth pairing. So the phone becomes a user. He
/// lies in the round after that too. When he is gone, the app finds the key of the owner by itself.
async fn nobody_pushes_the_owner_down_for_good() {
    let disk = fresh(async |world| {
        let mut owner = User::new(1);
        // The device sees the Bluetooth of the relay.
        let phone = std::mem::replace(&mut owner.person, Person::hidden(9));
        breaks_off(world, &owner, PROVED).await;
        let first = owner.maybe.borrow()[0].id;

        owner.between.replace(Some(refuses_keys(usize::MAX, None)));
        assert_eq!(owner.with_keys(world, 1, None).await, None);
        owner.person = Person::hidden(10);
        let got = owner.with_label(world, 1).await;
        assert_eq!(got, (Ok(Role::User), How::Label(1)));
        // The key of the user is `sure` now. He is still there at the next start, and lets only that one through.
        let second = owner.kept.borrow().as_ref().unwrap().id;
        owner
            .between
            .replace(Some(refuses_keys(usize::MAX, Some(second))));
        let got = tries(world, &owner).await;
        assert_eq!(got, (Ok(Role::User), How::Key, vec![second, first]));

        owner.between.take();
        owner.person = phone;
        let (got, how, tried) = tries(world, &owner).await;
        assert_eq!((got, how), (Ok(Role::Owner), How::Key));
        assert_eq!(tried, [second, first]);
        let removed = owner.meet(world, 1, async |app| {
            app.start().await?;
            app.phone_key().await?;
            app.asks(1, 4, &[]).await
        });
        assert_eq!(removed.await, Ok(0));
        // From now on one key is enough.
        let (got, how, tried) = tries(world, &owner).await;
        assert_eq!((got, how), (Ok(Role::Owner), How::Key));
        assert_eq!(tried, [first]);
    })
    .await;
    assert_eq!(disk.phones().len(), 1);
}

/// Why the label does not help a phone that the device knows without the app knowing it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Label {
    /// The place of the owner is taken.
    Owner,
    /// All places are taken.
    Full,
    /// The device has a phone with this address.
    Address,
}

/// He lies once. The label is refused, whatever the reason, and the round after it gets the phone in.
async fn the_keys_help_after_a_refused_label(label: Label) {
    fresh(async |world| {
        let before = match label {
            Label::Owner => 0,
            Label::Address => 1,
            Label::Full => 3,
        };
        for number in 0..before {
            world.button().await;
            User::new(20 + number).pair(world, 1).await.unwrap();
        }
        let mut user = User::new(1);
        breaks_off(world, &user, PROVED).await;
        match label {
            Label::Owner => {}
            Label::Address => user.forget_bluetooth(),
            Label::Full => user.person = Person::hidden(10),
        }
        // What the label alone says.
        world.button().await;
        let (role, reason) = match label {
            Label::Owner => (Role::Owner, Reason::OwnersPlace),
            _ => (Role::User, Reason::NotAllowed),
        };
        assert_eq!(user.pair(world, 1).await, no(reason), "{label:?}");

        user.between.replace(Some(refuses_keys(1, None)));
        let got = user.get_in(world, 1).await;
        assert_eq!(got, (Ok(role), How::KeyAfterLabel), "{label:?}");
    })
    .await;
}

/// Two pairings in a row break off, before or after the device has stored the phone.
async fn two_broken_pairings_in_a_row() {
    for (second, how) in [(CONFIRM, How::Label(2)), (PROVED, How::Key)] {
        fresh(async |world| {
            let owner = User::new(1);
            breaks_off(world, &owner, CONFIRM).await;
            breaks_off(world, &owner, second).await;
            let ids: Vec<_> = owner.maybe.borrow().iter().map(|kept| kept.id).collect();
            let (got, was, tried) = tries(world, &owner).await;
            assert_eq!((got, was), (Ok(Role::Owner), how));
            let expected = match how {
                How::Key => vec![ids[1]],
                _ => vec![ids[1], ids[0]],
            };
            assert_eq!(tried, expected);
        })
        .await;
    }
}

/// First the key that is `sure`, then those that are `maybe`, the newest first, then the older ones. A user tries each of
/// them once at every start.
async fn the_order_of_the_keys() {
    fresh(async |world| {
        world.button().await;
        assert_eq!(User::new(2).pair(world, 1).await, Ok(Role::Owner));
        let user = User::new(1);
        let mut sure = Vec::new();
        for _ in 0..3 {
            world.button().await;
            assert_eq!(user.pair(world, 1).await, Ok(Role::User));
            sure.push(user.kept.borrow().as_ref().unwrap().id);
        }
        for _ in 0..2 {
            breaks_off(world, &user, CONFIRM).await;
        }
        let maybe: Vec<_> = user.maybe.borrow().iter().map(|kept| kept.id).collect();
        let expected = vec![sure[2], maybe[1], maybe[0], sure[1], sure[0]];
        for _ in 0..2 {
            let got = tries(world, &user).await;
            assert_eq!(got, (Ok(Role::User), How::Key, expected.clone()));
        }
    })
    .await;
}

/// The owner became a user in another Bluetooth pairing, and then somebody with the label took that place. Only the older
/// key works.
async fn only_an_older_key_works() {
    fresh(async |world| {
        let mut owner = User::new(1);
        world.button().await;
        assert_eq!(owner.pair(world, 1).await, Ok(Role::Owner));
        let first = owner.kept.borrow().as_ref().unwrap().id;
        let phone = std::mem::replace(&mut owner.person, Person::hidden(10));
        world.button().await;
        assert_eq!(owner.pair(world, 1).await, Ok(Role::User));
        let second = owner.kept.borrow().as_ref().unwrap().id;
        assert_eq!(owner.older.borrow().len(), 1);

        let mut other = User::new(3);
        other.person = std::mem::replace(&mut owner.person, phone);
        world.button().await;
        assert_eq!(other.pair(world, 1).await, Ok(Role::User));
        let got = tries(world, &owner).await;
        assert_eq!(got, (Ok(Role::Owner), How::Key, vec![second, first]));
    })
    .await;
}

pub async fn run() {
    for bit in [0, 37, 127] {
        the_first_phone_gets_in_after(OtherId(bit)).await;
    }
    let reasons = [
        Reason::NotProved,
        Reason::Failed,
        Reason::NotAllowed,
        Reason::OwnersPlace,
    ];
    for last in [LosesConfirm, LosesProved, SaysProved]
        .into_iter()
        .chain(reasons.map(Says))
    {
        the_first_phone_gets_in_after(last).await;
    }
    nobody_pushes_the_owner_down_for_good().await;
    for label in [Label::Owner, Label::Full, Label::Address] {
        the_keys_help_after_a_refused_label(label).await;
    }
    two_broken_pairings_in_a_row().await;
    the_order_of_the_keys().await;
    only_an_older_key_works().await;
    fresh(async |world| {
        let (owner, user) = (User::new(1), User::new(2));
        world.button().await;
        assert_eq!(owner.pair(world, 1).await, Ok(Role::Owner));
        world.button().await;

        // What he sees of a proof with the label code, and of what follows.
        let done = user.meet(world, 1, async |app| {
            app.start().await.unwrap();
            assert_eq!(app.label_code().await, Ok(Role::User));
            let after = app.seen.borrow().len();
            app.asks(0x40, 3, &[0xAB]).await.unwrap();
            let seen = app.seen.borrow();
            // The ID goes over once unsealed, at the end of the answer to the share.
            let shows = |m: &&Vec<u8>| m.windows(16).any(|w| w == DEVICE_ID);
            assert_eq!(seen.iter().filter(shows).count(), 1);
            assert!(seen[after - 5].ends_with(&DEVICE_ID));
            // `Proved`, and the question and the answer that has the ID of the device.
            let sealed = seen.iter().map(|m| match m[..] {
                [0x1B, 18, 0, ref frame @ ..] => frame,
                ref frame => frame,
            });
            let sealed: Vec<_> = sealed.skip(after - 3).collect();
            assert_eq!(sealed.len(), 5);
            for frame in sealed {
                assert_eq!(frame[0], 0xC0);
                assert!(
                    !frame
                        .windows(4)
                        .any(|w| w == &DEVICE_ID[..4] || w[..2] == [0x40, 3])
                );
            }
        });
        done.await;
        world.did();
        world.ended();

        let (result, frames, _) = one(world, &user, usize::MAX, Nothing).await;
        assert!(result.is_ok());
        assert_eq!(world.did.borrow().len(), 4);
        world.did();
        world.ended();
        let (mut stopped, mut changed_before) = (0, 0);
        for at in 0..frames {
            for does in ALL {
                let (result, _, changed) = one(world, &user, at, does).await;
                if !changed {
                    // Nothing is sealed yet.
                    assert!(at < 5 && result.is_ok());
                    world.did();
                    world.ended();
                    continue;
                }
                let did = world.did();
                let ended = world.ended();
                // Hello, Welcome and three parts of the proof come before `Proved`.
                let is_sealed = at >= 5;
                let what = (at, does, &result, &ended);
                assert!(result.is_err(), "nobody noticed: {what:?}");
                // Never more than the app has sent, and never in another order.
                let good = [
                    (Role::User, "grown"),
                    (Role::User, "device"),
                    (Role::User, "grown"),
                    (Role::User, "grown"),
                ];
                assert!(good.starts_with(&did), "{what:?} {did:?}");
                if !is_sealed {
                    assert_eq!(did, [], "{what:?}");
                    changed_before += 1;
                    continue;
                }
                // The first command came through at most as often as the app sent it.
                assert!(did.len() <= (at - 5) / 2, "{what:?} {did:?}");
                // The app or the device has ended it, and nobody goes on. A lost frame shows only as silence,
                // and so does one that says that more of it follows.
                let is_to_device = at % 2 == 0;
                let seems_longer = at == 8 && matches!(does, Changes(1, _));
                if is_to_device && !matches!(does, Loses) && !seems_longer {
                    assert_eq!(ended, [Ended::Broken], "{what:?}");
                }
                stopped += 1;
            }
        }
        assert!(stopped == 9 * 9 && changed_before == 5 * 8, "{stopped}");
        // Nothing of that has hurt the phones.
        assert_eq!(user.come_back(world, 1).await, Ok(Role::User));
        assert_eq!(owner.come_back(world, 1).await, Ok(Role::Owner));
    })
    .await;
}
