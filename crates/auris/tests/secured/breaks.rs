//! The connection breaks at every packet, and the power goes at every write to flash. After each, both phones can get
//! back in, and nobody needs a factory reset.

use auris::connect::protocol::auris::{Reason, Role};

use super::{
    device::{Disk, World, air, device, fresh, pause},
    flash::Damage,
    phone::{App, How, No, User, no},
};

/// What a phone does while something breaks.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// The label code, as the first phone.
    First,
    /// The label code, as the second phone.
    Second,
    /// The label code, in its own old place, because the app is new.
    Again,
    /// The phone key, with new Bluetooth keys.
    Back,
    /// The owner removes the others.
    Forget,
}
use Way::*;

async fn work(way: Way, app: &App<'_>) -> Result<(), No> {
    app.start().await?;
    match way {
        First | Second | Again => app.label_code().await.map(drop),
        Back => app.phone_key().await.map(drop),
        Forget => {
            app.phone_key().await?;
            app.ask(1, 4, &[]).await.map(drop)
        }
    }
}

/// The state before, and who does it.
async fn before(way: Way) -> (Disk, User, User) {
    let (owner, user) = (User::new(1), User::new(2));
    let disk = fresh(async |world| {
        if way != First {
            world.button().await;
            owner.pair(world, 1).await.unwrap();
        }
        if [Again, Back, Forget].contains(&way) {
            world.button().await;
            user.pair(world, 1).await.unwrap();
        }
    })
    .await;
    match way {
        Again => user.forget_app(),
        Back => user.forget_bluetooth(),
        _ => {}
    }
    (disk, owner, user)
}

/// The same phones once more, as they were.
fn same(user: &User, number: u8) -> User {
    let copy = User::new(number);
    copy.kept.replace(user.kept.borrow().clone());
    copy.maybe.replace(user.maybe.borrow().clone());
    copy.older.replace(user.older.borrow().clone());
    copy.person.key.replace(user.person.key.borrow().clone());
    copy
}

#[derive(Default, Debug)]
struct Count {
    all: usize,
    /// The app had heard that it is paired.
    knew: usize,
    /// It had not, but the device has stored the phone, and the key gets it in. This is the case that needed a factory
    /// reset for the first phone, before the device sent its ID with its share.
    only_the_key: usize,
    /// The app had stored a key, and the device had not. So the person uses the label.
    label_after_key: usize,
    /// The app had no key.
    label: usize,
    /// The device has an owner, and no app can use it. Only a factory reset helps.
    locked_out: usize,
}

/// Whoever was in the middle of something gets in now, and so does the other one. `stored` are the IDs in flash after a
/// power cut.
async fn afterwards(
    world: &World<'_, '_>,
    way: Way,
    owner: &User,
    user: &User,
    stored: Option<Vec<[u8; 16]>>,
    count: &mut Count,
) {
    count.all += 1;
    let doer = if [First, Forget].contains(&way) {
        owner
    } else {
        user
    };
    let role = match way {
        First | Forget => Role::Owner,
        _ => Role::User,
    };
    let knew = doer.kept.borrow().is_some();
    let maybe: Vec<_> = doer.maybe.borrow().iter().map(|kept| kept.id).collect();
    assert!(maybe.len() + usize::from(knew) <= 1, "{way:?}");
    let (mut got, how) = doer.get_in(world, 1).await;
    match how {
        How::Key if knew => count.knew += 1,
        How::Key => count.only_the_key += 1,
        // The app has heard that it is paired, so the device has to know the key. Only one that the app is not sure of may
        // fail.
        How::Label(_) if knew => panic!("the device does not know a phone that is paired"),
        How::Label(0) => count.label += 1,
        How::Label(_) => count.label_after_key += 1,
        How::KeyAfterLabel => panic!("nobody lies here, so the first round is enough"),
    }
    if let (Some(stored), [maybe]) = (stored, &maybe[..]) {
        // The label is no way around a key that the device has.
        assert_eq!(stored.contains(maybe), how == How::Key, "{way:?}");
    }
    if got == no(Reason::OwnersPlace) {
        count.locked_out += 1;
        world.factory_reset().await;
        doer.forget_bluetooth();
        world.button().await;
        got = doer.pair(world, 1).await;
    }
    assert_eq!(got, Ok(role), "{way:?} {how:?}");
    if way != First {
        assert_eq!(owner.come_back(world, 2).await, Ok(Role::Owner));
    }
}

/// No phone is left that nobody uses. A break in the middle of `ForgetOthers` may leave the other one.
fn nobody_is_left_over(disk: &Disk, way: Way, doer: &User) {
    let phones = disk.phones();
    let kept = doer.kept.borrow().as_ref().unwrap().id;
    assert!(phones.iter().any(|phone| phone.id.0 == kept), "{way:?}");
    match way {
        First => assert_eq!(phones.len(), 1),
        Second | Again | Back => assert_eq!(phones.len(), 2, "{way:?}"),
        Forget => assert!((1..=2).contains(&phones.len())),
    }
}

pub async fn run() {
    let mut locked_out = 0;
    for way in [First, Second, Again, Back, Forget] {
        let (disk, owner, user) = before(way).await;
        let breaks = connection_breaks(way, &disk, &owner, &user).await;
        println!("{way:?}, a break at each packet: {breaks:?}");
        let cuts = power_goes(way, &disk, &owner, &user).await;
        println!("{way:?}, a power cut at each write: {cuts:?}");
        let pairs = [First, Second, Again].contains(&way);
        for count in [breaks, cuts] {
            // Otherwise this would not have tried what it is for.
            assert_eq!(count.only_the_key > 0, pairs, "{way:?}");
            assert_eq!(count.label_after_key > 0, pairs, "{way:?}");
            assert_eq!(count.label > 0, pairs, "{way:?}");
            locked_out += count.locked_out;
        }
    }
    assert_eq!(locked_out, 0, "only a factory reset helped");
}

async fn connection_breaks(way: Way, disk: &Disk, owner: &User, user: &User) -> Count {
    let mut count = Count::default();
    for packets in 1.. {
        let (owner, user) = (same(owner, 1), same(user, 2));
        let doer = if [First, Forget].contains(&way) {
            &owner
        } else {
            &user
        };
        let mut is_whole = false;
        let run = async |world: &World<'_, '_>| {
            world.button().await;
            is_whole = doer
                .meet(world, 1, async |app| {
                    app.breaks_after.set(Some(packets));
                    let done = work(way, app).await;
                    assert!(done == Ok(()) || done == Err(No::Silent), "{done:?}");
                    done.is_ok()
                })
                .await;
            // The door may still be at work for it.
            pause(400).await;
            // The last run did not break, so it does not count.
            let mut whole = Count::default();
            let count = if is_whole { &mut whole } else { &mut count };
            afterwards(world, way, &owner, &user, None, count).await;
        };
        let (after, is_done) = device(disk.clone(), air(), run).await;
        assert!(is_done);
        nobody_is_left_over(&after, way, doer);
        if is_whole {
            assert_eq!(count.all, packets - 1);
            assert!(packets > 10);
            return count;
        }
    }
    unreachable!()
}

async fn power_goes(way: Way, disk: &Disk, owner: &User, user: &User) -> Count {
    let mut count = Count::default();
    for writes in 0.. {
        for damage in [Damage::Nothing, Damage::Half, Damage::All] {
            let (owner, user) = (same(owner, 1), same(user, 2));
            let doer = if [First, Forget].contains(&way) {
                &owner
            } else {
                &user
            };
            let mut disk = disk.clone();
            disk.sim.left = Some((writes, damage));
            let run = async |world: &World<'_, '_>| {
                world.button().await;
                let done = doer.meet(world, 1, async |app| work(way, app).await).await;
                assert_eq!(done, Ok(()));
                pause(400).await;
            };
            let (disk, is_whole) = device(disk, air(), run).await;
            if is_whole {
                assert!(writes > 1, "{way:?} writes to flash only {writes} times");
                return count;
            }
            let phones = disk.phones();
            let owners = phones
                .iter()
                .filter(|p| p.role == auris_pairing::Role::Owner);
            assert!(owners.count() <= 1);
            let stored = phones.iter().map(|phone| phone.id.0).collect();
            let run = async |world: &World<'_, '_>| {
                afterwards(world, way, &owner, &user, Some(stored), &mut count).await;
            };
            let (after, is_done) = device(disk, air(), run).await;
            assert!(is_done);
            nobody_is_left_over(&after, way, doer);
        }
    }
    unreachable!()
}
