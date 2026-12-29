//! Breaks connections, starts the device again, and looks at both sides after each time.

use std::{cell::RefCell, collections::BTreeMap};

use auris::{
    connect::{
        Ended,
        protocol::{
            EndedBy,
            auris::{Reason, Role},
        },
    },
    embassy_futures::select::select4,
    embassy_time::{Duration, Instant, Timer},
};
use auris_phone::known::Kept;

use super::{
    device::{CUT_AFTER, Disk, World, air, device_with, pause},
    fan::{Done, FORBIDDEN, Fan, LEASE_MS},
    flash::{Damage, Rng},
    phone::{App, No, REPLY, User, no},
    remote::{Cut, Remote, Stage, Want},
};

const BREAKS: u32 = 200;
/// The place of the phone that has never paired.
const STRANGER: usize = 3;

/// How a break came, for the table at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum How {
    Leaves,
    OutOfReach,
    Replayed,
    Restart,
    PowerCut,
}

#[derive(Debug, Default)]
struct Seen {
    breaks: u32,
    of_each: BTreeMap<(Stage, How), u32>,
    /// The phone held the lease when its connection broke.
    with_lease: u32,
    both_phones: u32,
    background: u32,
    refused_strangers: u32,
    not_even_encrypted: u32,
    stranger_beside: BTreeMap<Stage, u32>,
    late_commands: u32,
    ends: [u32; 3],
}

impl Seen {
    fn add(&mut self, stage: Stage, how: How) {
        self.breaks += 1;
        *self.of_each.entry((stage, how)).or_default() += 1;
    }
}

async fn until(what: &str, ms: u64, is_so: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_so() {
        assert!(start.elapsed().as_millis() < ms, "never: {what}");
        Timer::after_micros(500).await;
    }
}

/// Looks all the time. The motor may turn only while a phone can still believe that it steers.
async fn watch(fan: &Fan, phones: &[Remote; 2]) -> ! {
    loop {
        let steers = phones.iter().any(Remote::may_steer);
        assert!(
            !fan.motor.get() || steers,
            "the motor is on without a lease"
        );
        Timer::after_millis(1).await;
    }
}

/// Both phones are connected, have their roles, and know the same as the device.
async fn all_is_right(fan: &Fan, phones: &[Remote; 2], done: &Done) {
    for phone in phones {
        phone.busy.set(false);
        phone.background.set(false);
        phone.on.set(true);
    }
    let is_quiet = || phones.iter().all(Remote::is_quiet) && fan.waiting.get() == 0;
    until("both phones are back", 30_000, is_quiet).await;
    // An old command or an old lease would show itself now, and the last records arrive.
    pause(30).await;
    for phone in phones {
        // A lease may run out in this moment, and that is one change more.
        let is_same = || phone.synced.borrow().records == *fan.truth.borrow();
        until("the phone knows the same as the device", 20, is_same).await;
        assert!(phone.knows_its_lease(), "nobody has told it of the end");
        phone.compare(done);
    }
}

/// A phone that has come back has no lease, and one that it had before is worth nothing.
async fn needs_a_new_lease(phone: &Remote, done: &Done) {
    if phone.holds.get() {
        return;
    }
    let before = phone.counts.get().refused;
    phone.wants.borrow_mut().push_back(phone.command(1));
    until("an answer", 2_000, || phone.is_quiet()).await;
    phone.compare(done);
    assert_eq!(phone.counts.get().refused, before + 1);
}

/// Somebody connects who has never paired, encrypts, and asks for everything, after Hello and after a wrong proof. It goes on
/// until the phone beside it is ready.
async fn stranger(world: &World<'_, '_>, beside: &Remote, seen: &RefCell<Seen>) {
    let person = User::new(9);
    // Without the button, not even Bluetooth lets it in. The button may have been pressed a moment ago for somebody else.
    let asks_nothing = async |app: &App<'_>| app.start().await;
    if person.meet(world, STRANGER, asks_nothing).await == Err(No::Silent) {
        seen.borrow_mut().not_even_encrypted += 1;
    }
    person.forget_bluetooth();
    world.button().await;
    beside.on.set(true);
    let beside = &beside.stage;
    let asks = person.meet(world, STRANGER, async |app| {
        let mut stages = Vec::new();
        app.start().await.unwrap();
        for what in ["nothing", "a wrong key"] {
            for (group, kind, fields) in FORBIDDEN {
                stages.push(beside.get());
                let refused = app.asks(group, kind, fields).await;
                assert_eq!(
                    refused,
                    Ok(Reason::NotProved as u8),
                    "after {what}: {group} {kind}"
                );
            }
            let kept = Kept {
                device: super::device::DEVICE_ID,
                id: [9; 16],
                key: [9; 32],
            };
            assert_eq!(app.phone_key_of(&kept).await, no(Reason::NotProved));
        }
        for (group, kind, fields) in FORBIDDEN.into_iter().cycle() {
            stages.push(beside.get());
            let refused = app.asks(group, kind, fields).await;
            assert_eq!(
                refused,
                Ok(Reason::NotProved as u8),
                "beside: {group} {kind}"
            );
            if beside.get() == Stage::Ready {
                break;
            }
        }
        // If the device had sent it anything else, such as a record, `asks` would have failed.
        stages
    });
    for stage in asks.await {
        *seen.borrow_mut().stranger_beside.entry(stage).or_default() += 1;
    }
    seen.borrow_mut().refused_strangers += 1;
}

/// From one start of the device to the next, with so many breaks between. It ends with a power cut, or with both phones
/// away.
#[allow(clippy::too_many_arguments)]
async fn one_run(
    world: &World<'_, '_>,
    fan: &Fan,
    phones: &[Remote; 2],
    done: &Done,
    rng: &mut Rng,
    mut left: u32,
    restarts: bool,
    seen: &RefCell<Seen>,
) {
    all_is_right(fan, phones, done).await;
    while left > 0 || restarts {
        let at = rng.below(2);
        let (phone, other) = (&phones[at], &phones[1 - at]);
        // Everything that can break is reached by a new connection, except the last stage.
        let stages = [
            Stage::Encryption,
            Stage::Hello,
            Stage::Proof,
            Stage::Label,
            Stage::Sync,
            Stage::Ready,
            Stage::Ready,
            Stage::Ready,
        ];
        let mut stage = stages[rng.below(stages.len())];
        // The app of the owner needs a factory reset for that, and that is another test.
        if stage == Stage::Label && phone.role == Role::Owner {
            stage = Stage::Proof;
        }
        if stage < Stage::Ready {
            // This is a disconnect too, but nothing is checked before the next one, so it does not count.
            phone.on.set(false);
            until("it leaves", 5_000, || phone.stage.get() == Stage::Away).await;
            if stage == Stage::Label {
                phone.user.forget_app();
                phone.label.set(true);
            }
            if stage == Stage::Encryption && rng.below(2) == 0 {
                phone.user.forget_bluetooth();
            }
            other.busy.set(rng.below(2) == 0);
            if rng.below(6) == 0 {
                // It has the place of the phone that has left. The other one steers, or proves itself just then.
                if rng.below(2) == 0 {
                    other.on.set(false);
                    until("it leaves", 5_000, || other.stage.get() == Stage::Away).await;
                    if other.role == Role::User && rng.below(2) == 0 {
                        other.user.forget_app();
                        other.label.set(true);
                    }
                }
                stranger(world, other, seen).await;
            }
            fan.changes();
            phone.on.set(true);
        } else {
            for phone in phones {
                phone.busy.set(rng.below(4) > 0);
            }
            let ms = rng.below(1_500) as u64;
            pause(ms).await;
        }
        if rng.below(5) == 0 && other.stage.get() == Stage::Ready {
            other.background.set(true);
            seen.borrow_mut().background += 1;
        }
        let in_time = || phone.stage.get() >= stage;
        until("the stage", 30_000, in_time).await;
        // Somewhere inside the stage, as long as it took the last time.
        let most = match stage {
            Stage::Ready => 800_000,
            _ => phone.lasts.borrow().get(&stage).copied().unwrap_or(2_000),
        };
        let start = Instant::now();
        let wait = rng.below(most.max(1) as usize) as u64;
        let is_last = left == 0;
        if is_last && stage == Stage::Label {
            let damage = match rng.below(4) {
                0 => Damage::Nothing,
                1 => Damage::Half,
                2 => Damage::Scrambled(rng.next()),
                _ => Damage::All,
            };
            *CUT_AFTER.lock().unwrap() = Some((rng.below(3), damage));
            // The world ends in there, or the phone is stored without a write to flash.
            let is_in = || phone.stage.get() == Stage::Ready;
            until("it is in", 60_000, is_in).await;
            // It needed fewer writes than that. So the power goes now, and the flash is whole.
            CUT_AFTER.lock().unwrap().take();
        }
        while start.elapsed().as_micros() < wait && phone.stage.get() == stage {
            if rng.below(20) == 0 {
                fan.changes();
            }
            // In small steps, because most stages take only a few milliseconds.
            Timer::after_micros((wait / 20).clamp(100, 5_000)).await;
        }
        let stage = phone.stage.get();
        if stage == Stage::Away {
            panic!("the connection has ended by itself");
        }
        seen.borrow_mut().with_lease += u32::from(phone.holds.get());
        if is_last {
            seen.borrow_mut().add(stage, How::Restart);
            return;
        }
        let (how, cut) = match rng.below(4) {
            0 if stage == Stage::Ready && phone.has_an_old_command() => {
                let of_this_one = rng.below(2) == 0;
                (How::Replayed, Cut::Replays { of_this_one })
            }
            0 | 1 => (How::Leaves, Cut::Leaves),
            _ => {
                let ms = 1 + rng.below(2 * usize::from(LEASE_MS)) as u64;
                (How::OutOfReach, Cut::OutOfReach(ms))
            }
        };
        // Something was on its way in the same moment.
        if stage == Stage::Ready && rng.below(2) == 0 {
            phone.wants.borrow_mut().push_back(Want::Take(1_000));
            phone.wants.borrow_mut().push_back(phone.command(1));
            pause(rng.below(40) as u64).await;
        }
        if phone.stage.get() == Stage::Away {
            panic!("the connection has ended by itself");
        }
        if how == How::Replayed {
            phone.background.set(false);
        }
        phone.breaks(cut);
        seen.borrow_mut().add(stage, how);
        left -= 1;
        until("the cut", 3_000, || phone.cut.get().is_none()).await;
        if rng.below(4) == 0 && other.stage.get() > Stage::Away {
            // The other one goes in the same moment, for example because the device was carried away.
            seen.borrow_mut().add(other.stage.get(), How::OutOfReach);
            left = left.saturating_sub(1);
            seen.borrow_mut().both_phones += 1;
            other.breaks(Cut::OutOfReach(1 + rng.below(500) as u64));
            until("the other cut", 3_000, || other.cut.get().is_none()).await;
        }
        for _ in 0..rng.below(3) {
            fan.changes();
        }
        all_is_right(fan, phones, done).await;
        needs_a_new_lease(phone, done).await;
    }
    // Nobody is there any more, so nothing may be on.
    phones.iter().for_each(|phone| phone.on.set(false));
    let nobody = || phones.iter().all(|phone| phone.stage.get() == Stage::Away);
    until("both leave", 5_000, nobody).await;
    pause(10).await;
    assert!(!fan.motor.get(), "the motor is on, and nobody is there");
}

const SEED: u64 = 1;

fn seed() -> u64 {
    let given = std::env::var("AURIS_SEED").ok();
    given.map_or(SEED, |seed| seed.parse().expect("AURIS_SEED is a number"))
}

pub async fn run() {
    let done: &'static Done = Box::leak(Box::default());
    let seed = seed();
    let mut rng = Rng(seed);
    let phones = [(1, Role::Owner), (2, Role::User)]
        .map(|(number, role)| Remote::new(User::new(number), role, number.into(), Rng(rng.next())));
    // Both prove the label code once.
    let mut disk = super::device::fresh(async |world| {
        for phone in &phones {
            world.button().await;
            assert_eq!(phone.user.pair(world, 1).await, Ok(phone.role));
        }
    })
    .await;
    disk = a_phone_stops_listening(disk, &phones[0], done).await;
    disk = a_lease_is_taken_when_it_ends(disk, &phones[0], done).await;
    disk = a_program_drops_its_sessions(disk, &phones[0], done).await;
    let seen = RefCell::new(Seen::default());
    let mut runs = 0;
    while seen.borrow().breaks < BREAKS {
        let run_seed = rng.next();
        let mut rng = Rng(run_seed);
        let before = seen.borrow().breaks;
        let breaks = 1 + rng.below(12) as u32;
        let restarts = before + breaks < BREAKS;
        println!("start {runs}, seed {seed}, its own {run_seed:#x}, after {before} breaks");
        disk = start(disk, &phones, done, rng, breaks, restarts, &seen).await;
        runs += 1;
    }
    let seen = seen.into_inner();
    for ((stage, how), n) in &seen.of_each {
        println!("{stage:?}, {how:?}: {n}");
    }
    println!("{seen:?}");
    phones
        .iter()
        .for_each(|phone| println!("{:?}: {:?}", phone.role, phone.counts.get()));
    if seed != SEED {
        return;
    }
    // Nothing here is worth much if it never happened. With other numbers, something rare can be missing.
    for stage in [
        Stage::Away,
        Stage::Encryption,
        Stage::Hello,
        Stage::Proof,
        Stage::Label,
        Stage::Sync,
        Stage::Ready,
    ] {
        assert!(
            seen.stranger_beside.contains_key(&stage),
            "beside a phone in {stage:?}"
        );
    }
    for stage in [
        Stage::Encryption,
        Stage::Hello,
        Stage::Proof,
        Stage::Label,
        Stage::Sync,
    ] {
        let all = seen.of_each.iter().filter(|((at, _), _)| *at == stage);
        assert!(all.map(|(_, n)| n).sum::<u32>() > 2, "{stage:?}");
    }
    for how in [
        How::Leaves,
        How::OutOfReach,
        How::Replayed,
        How::Restart,
        How::PowerCut,
    ] {
        assert!(seen.of_each.keys().any(|(_, of)| *of == how), "{how:?}");
    }
    let sum = |of: fn(&super::remote::Counts) -> u32| -> u32 {
        phones.iter().map(|phone| of(&phone.counts.get())).sum()
    };
    for (what, n) in [
        ("held a lease", seen.with_lease),
        ("both phones", seen.both_phones),
        ("in the background", seen.background),
        ("strangers", seen.refused_strangers),
        ("strangers without the button", seen.not_even_encrypted),
        ("leases that ran out", seen.ends[0]),
        ("leases given back", seen.ends[1]),
        ("leases that ended with the connection", seen.ends[2]),
        ("commands after their lease", seen.late_commands),
        ("renewed", sum(|n| n.renewed)),
        ("taken by the other", sum(|n| n.taken)),
        ("not renewed", sum(|n| n.not_renewed)),
        ("commands done", sum(|n| n.done)),
        ("commands refused", sum(|n| n.refused)),
        ("commands without an answer", sum(|n| n.not_known)),
        ("new Bluetooth keys", sum(|n| n.new_bluetooth_keys)),
        ("label codes", sum(|n| n.label_codes)),
    ] {
        assert!(n > 0, "never: {what}");
    }
}

/// A record that nobody hears would be missing for ever. So the connection ends, and the phone gets it when it comes back.
async fn a_phone_stops_listening(disk: Disk, phone: &Remote, done: &'static Done) -> Disk {
    let fan: &'static Fan = Box::leak(Box::new(Fan::new(Rng(1), done)));
    let (disk, is_done) = device_with(disk, air(), Some(fan), async |world| {
        let talk = async |app: &App<'_>| {
            app.start().await.unwrap();
            app.phone_key().await.unwrap();
            app.throw(2, 1, &[0; 8]).unwrap();
            // The records, and that this is all.
            while app.message().await.unwrap()[..2] != [2, 129] {}
            app.subscribe(REPLY, false).await.unwrap();
            pause(100).await;
            assert!(app.is_connected(), "nothing was lost yet");
            fan.changes();
            pause(100).await;
            assert!(!app.is_connected());
        };
        phone.user.meet(world, 1, talk).await;
    })
    .await;
    assert!(is_done);
    assert_eq!(fan.ended.take(), [Ended::Broken]);
    disk
}

/// The app asks again in the moment in which its lease ends. It may hear of the end first or not at all, but never after it
/// has the new one.
async fn a_lease_is_taken_when_it_ends(disk: Disk, phone: &Remote, done: &'static Done) -> Disk {
    const TIME_MS: u8 = 40;
    let fan: &'static Fan = Box::leak(Box::new(Fan::new(Rng(1), done)));
    let (disk, is_done) = device_with(disk, air(), Some(fan), async |world| {
        let talk = async |app: &App<'_>| {
            app.start().await.unwrap();
            app.phone_key().await.unwrap();
            let (mut before, mut busy, mut without) = (0, 0, 0);
            for step in 0..80 {
                let start = Instant::now();
                app.throw(3, 1, &[1, TIME_MS, 0]).unwrap();
                assert_eq!(app.message().await.unwrap()[..2], [3, 129]);
                let at = start + Duration::from_micros(36_000 + step * 100);
                Timer::at(at).await;
                app.throw(3, 1, &[1, TIME_MS, 0]).unwrap();
                let mut message = app.message().await.unwrap();
                let heard = message[..2] == [3, 131];
                if heard {
                    message = app.message().await.unwrap();
                }
                match (message[1], heard) {
                    (129, true) => before += 1,
                    (129, false) => without += 1,
                    _ => {
                        assert_eq!(message[4], Reason::Busy as u8);
                        busy += 1;
                        if !heard {
                            assert_eq!(app.message().await.unwrap()[..2], [3, 131]);
                        }
                        continue;
                    }
                }
                let start = Instant::now();
                // The next message is the end of the new one, and not that of the old one.
                assert_eq!(app.message().await.unwrap()[..2], [3, 131]);
                assert!(start.elapsed().as_millis() > 30, "the end of the old lease");
            }
            println!("asked when it ended: {before} heard of the end, {without} did not, {busy} were told `Busy`");
            assert!(before > 0 && without > 0);
        };
        phone.user.meet(world, 1, talk).await;
    })
    .await;
    assert!(is_done);
    disk
}

/// The program leaves the loop of a phone early, more often than there are places. Nothing of that phone may stay.
async fn a_program_drops_its_sessions(disk: Disk, phone: &Remote, done: &'static Done) -> Disk {
    let fan: &'static Fan = Box::leak(Box::new(Fan::new(Rng(1), done)));
    let gets = async |app: &App<'_>, what: [u8; 2]| loop {
        let message = app.message().await.unwrap();
        if message[..2] == what {
            return;
        }
        assert_eq!(message[0], 0x41, "instead of {what:?}: {message:?}");
    };
    let (disk, is_done) = device_with(disk, air(), Some(fan), async |world| {
        for n in 0..4 {
            let talk = async |app: &App<'_>| {
                app.start().await.unwrap();
                pause(1).await;
                assert!(
                    !fan.motor.get(),
                    "the phone has gone, and the motor goes on"
                );
                app.phone_key().await.unwrap();
                app.throw(2, 1, &[0; 8]).unwrap();
                gets(app, [2, 129]).await;
                if n == 3 {
                    return;
                }
                let [low, high] = LEASE_MS.to_le_bytes();
                app.throw(3, 1, &[1, low, high]).unwrap();
                gets(app, [3, 129]).await;
                app.throw(0x40, 1, &[50]).unwrap();
                gets(app, [0x40, 129]).await;
                assert!(fan.motor.get());
                fan.leaves.signal(());
                until("the end", 1_000, || !app.is_connected()).await;
            };
            phone.user.meet(world, 1, talk).await;
        }
    })
    .await;
    assert!(is_done);
    assert_eq!(fan.ends.take(), [EndedBy::Connection; 3]);
    done.0[0].borrow_mut().clear();
    disk
}

async fn start(
    disk: Disk,
    phones: &[Remote; 2],
    done: &'static Done,
    mut rng: Rng,
    breaks: u32,
    restarts: bool,
    seen: &RefCell<Seen>,
) -> Disk {
    let fan: &'static Fan = Box::leak(Box::new(Fan::new(Rng(rng.next()), done)));
    let (disk, is_done) = device_with(disk, air(), Some(fan), async |world| {
        let script = one_run(world, fan, phones, done, &mut rng, breaks, restarts, seen);
        let [a, b] = phones;
        select4(
            Box::pin(script),
            watch(fan, phones),
            Box::pin(a.life(world, b)),
            Box::pin(b.life(world, a)),
        )
        .await;
    })
    .await;
    let mut seen = seen.borrow_mut();
    if !is_done {
        seen.add(Stage::Label, How::PowerCut);
    }
    seen.late_commands += fan.too_late.get();
    for by in fan.ends.take() {
        let at = match by {
            EndedBy::Time => 0,
            EndedBy::Release => 1,
            EndedBy::Connection => 2,
        };
        seen.ends[at] += 1;
    }
    for phone in phones {
        phone.restarts();
        phone.compare(done);
    }
    disk
}
