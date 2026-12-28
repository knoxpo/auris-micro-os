//! The connection breaks at every packet, and the power goes at every write to flash. After each, both phones can get
//! back in, or the one case that is known comes: the first phone is the owner, and its app does not know that.

use auris::connect::protocol::auris::{Reason, Role};

use super::{
    device::{Disk, World, air, device, fresh, pause},
    flash::Damage,
    phone::{App, No, User, no},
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
    copy.person.key.replace(user.person.key.borrow().clone());
    copy
}

#[derive(Default, Debug)]
struct Count {
    all: usize,
    /// The owner is in flash, and the app does not know the device.
    locked_out: usize,
}

/// Whoever was in the middle of something gets in now, and so does the other one.
async fn afterwards(world: &World<'_, '_>, way: Way, owner: &User, user: &User, count: &mut Count) {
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
    if doer.kept.borrow().is_some() {
        // The app knows the device. Only its Bluetooth keys may be missing.
        let mut got = doer.come_back(world, 1).await;
        if got == Err(No::Silent) {
            doer.forget_bluetooth();
            world.button().await;
            got = doer.come_back(world, 1).await;
        }
        if way == Again && got == no(Reason::NotProved) {
            panic!("the app has kept a key that the device does not know");
        }
        assert_eq!(got, Ok(role), "{way:?}");
    } else {
        world.button().await;
        let mut got = doer.pair(world, 1).await;
        if got == Err(No::Silent) {
            // The phone kept Bluetooth keys that the device does not have.
            doer.forget_bluetooth();
            got = doer.pair(world, 1).await;
        }
        if way == First && got == no(Reason::OwnersPlace) {
            // It has the key, but not the ID of the device. The label does not give that.
            count.locked_out += 1;
            assert!(doer.half.borrow().is_some());
            world.factory_reset().await;
            doer.forget_bluetooth();
            world.button().await;
            got = doer.pair(world, 1).await;
        }
        if way == Second && got == no(Reason::NotAllowed) {
            // It is a user already, with Bluetooth keys that the phone did not keep.
            panic!("a user is locked out");
        }
        assert_eq!(got, Ok(role), "{way:?}");
    }
    if way != First {
        assert_eq!(owner.come_back(world, 2).await, Ok(Role::Owner));
    }
}

pub async fn run() {
    for way in [First, Second, Again, Back, Forget] {
        let (disk, owner, user) = before(way).await;
        let count = connection_breaks(way, &disk, &owner, &user).await;
        println!("{way:?}, a break at each packet: {count:?}");
        assert_eq!(count.locked_out > 0, way == First, "{count:?}");
        let count = power_goes(way, &disk, &owner, &user).await;
        println!("{way:?}, a power cut at each write: {count:?}");
        assert_eq!(count.locked_out > 0, way == First, "{count:?}");
    }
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
            afterwards(world, way, &owner, &user, &mut count).await;
        };
        assert!(device(disk.clone(), air(), run).await.1);
        if is_whole {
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
            let run = async |world: &World<'_, '_>| {
                afterwards(world, way, &owner, &user, &mut count).await;
            };
            assert!(device(disk, air(), run).await.1);
        }
    }
    unreachable!()
}
