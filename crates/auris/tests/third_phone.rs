//! A device with three connections. State, leases and proofs have places for two phones, so the third one can only hear that.
//! It may not hold up the others.
#![deny(warnings)]

#[path = "secured/world.rs"]
#[allow(dead_code, reason = "shared with `secured.rs`")]
mod world;

use std::cell::Cell;

use auris::{
    connect::protocol::{
        EndedBy,
        auris::{Reason, Role},
    },
    embassy_futures::join::join3,
    embassy_time::Instant,
};
use world::{
    aes,
    device::{self, Disk, World, air, device_with, pause},
    fan::{Done, FORBIDDEN, Fan},
    flash::Rng,
    phone::{App, No, User},
};

/// How many phones the device serves at once.
const CONNECTIONS: usize = 3;
const LEASE_MS: u16 = 500;

/// The number of messages of this kind until a pause.
async fn hears(app: &App<'_>, what: [u8; 2]) -> usize {
    app.patience_ms.set(20);
    let mut found = 0;
    while let Ok(message) = app.message().await {
        found += usize::from(message[..2] == what);
    }
    assert!(app.is_connected());
    app.patience_ms.set(5_000);
    found
}

async fn comes_back(app: &App<'_>, role: Role) {
    app.start().await.unwrap();
    assert_eq!(app.phone_key().await, Ok(role));
    app.throw(2, 1, &[0; 8]).unwrap();
    assert_eq!(hears(app, [2, 129]).await, 1);
}

async fn until(is_so: impl Fn() -> bool) {
    while !is_so() {
        pause(1).await;
    }
}

async fn three(world: &World<'_, '_>, fan: &Fan, users: &[User; 3]) {
    let (ready, steers, over) = (Cell::new(0), Cell::new(false), Cell::new(false));
    let owner = users[0].meet(world, 1, async |app| {
        comes_back(app, Role::Owner).await;
        ready.update(|n| n + 1);
        until(|| steers.get()).await;
        let [low, high] = LEASE_MS.to_le_bytes();
        let start = Instant::now();
        app.throw(3, 1, &[1, low, high]).unwrap();
        app.throw(0x40, 1, &[50]).unwrap();
        until(|| fan.motor.get()).await;
        until(|| !fan.motor.get()).await;
        let took = start.elapsed().as_millis();
        assert!((495..=510).contains(&took), "the motor ran {took} ms");
        assert_eq!(hears(app, [3, 131]).await, 1);
        over.set(true);
    });
    let other = users[1].meet(world, 2, async |app| {
        comes_back(app, Role::User).await;
        ready.update(|n| n + 1);
        until(|| fan.motor.get()).await;
        // The new speed, while the third phone asks and asks.
        assert_eq!(hears(app, [0x41, 129]).await, 1);
        until(|| over.get()).await;
    });
    let third = async {
        until(|| ready.get() == 2).await;
        world.button().await;
        let asks = users[2].meet(world, 3, async |app| {
            steers.set(true);
            until(|| fan.motor.get()).await;
            let start = Instant::now();
            app.start().await.unwrap();
            let took = start.elapsed().as_millis();
            assert!(took < 50, "Welcome came after {took} ms");
            let mut asked = 0;
            while !over.get() {
                for (group, kind, fields) in FORBIDDEN {
                    let refused = app.asks(group, kind, fields).await;
                    assert_eq!(refused, Ok(Reason::NotProved as u8), "{group} {kind}");
                    asked += 1;
                }
                let proof = app.prove(&[0]).await;
                assert!(
                    matches!(proof, Err(No::Refused(reason, _)) if reason == Reason::Busy as u8)
                );
            }
            asked
        });
        asks.await
    };
    let (.., asked) = join3(owner, other, third).await;
    println!("the third phone asked {asked} times");
    assert!(asked > 50);
    assert_eq!(fan.ends.take(), [EndedBy::Time]);
    // Now there is a place. The device has not kept the Bluetooth keys of a phone that proved nothing.
    users[2].forget_bluetooth();
    world.button().await;
    assert_eq!(users[2].pair(world, 3).await, Ok(Role::User));
}

#[auris::task]
async fn all() {
    let users = [1, 2, 9].map(User::new);
    let disk: Disk = device::fresh(async |world| {
        for (user, role) in users.iter().zip([Role::Owner, Role::User]) {
            world.button().await;
            assert_eq!(user.pair(world, 1).await, Ok(role));
        }
    })
    .await;
    let done: &'static Done = Box::leak(Box::default());
    let fan: &'static Fan = Box::leak(Box::new(Fan::new(Rng(1), done)));
    let (_, is_done) = device_with(disk, air(), Some(fan), async |world| {
        three(world, fan, &users).await;
    })
    .await;
    assert!(is_done);
    world::done();
}

#[test]
fn a_phone_without_a_place_holds_up_nobody() {
    world::run(all);
}
