//! The same phone disconnects again and again, at every stage. After each time it comes back once completely: it gets its role,
//! and the state is right. The light is off, and neither memory nor stack has grown.

use core::sync::atomic::Ordering::Relaxed;

use auris::{
    connect::protocol::auris::Reason,
    embassy_time::{Instant, Timer},
    println,
};
use heapless::Vec;

use super::{
    LEFT, LIGHT, NOW, STATE,
    app::Phone,
    check, info,
    known::Proof,
    memory,
    messages::{Light, Mode},
};

/// How often the phone goes. `AURIS_BREAKS=2000 scripts/emulator.sh connect-test ...` builds another number.
const BREAKS: u32 = match option_env!("AURIS_BREAKS") {
    None => 200,
    Some(text) => {
        let (mut n, mut at) = (0, 0);
        while at < text.len() {
            n = n * 10 + (text.as_bytes()[at] - b'0') as u32;
            at += 1;
        }
        n
    }
};
const SEED: u32 = 1;

/// Where the phone goes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum At {
    BeforeHello,
    AfterWelcome,
    InTheProof,
    Proved,
    InTheSync,
    WithTheLease,
    InACommand,
    AfterTheLease,
    AnOldCommand,
    /// Not one of the breaks: the phone has come back, and has its role and the state.
    Back,
}
const ALL: [At; 9] = [
    At::BeforeHello,
    At::AfterWelcome,
    At::InTheProof,
    At::Proved,
    At::InTheSync,
    At::WithTheLease,
    At::InACommand,
    At::AfterTheLease,
    At::AnOldCommand,
];

/// What the app keeps between its connections.
#[derive(Default)]
pub struct Kept {
    connections: u32,
    pub start: u32,
    pub revision: u32,
    /// The mode and the level.
    pub light: Option<[u8; 2]>,
    /// The device has said that this is all.
    pub is_whole: bool,
    /// A command as it went over the air.
    old: Option<Vec<u8, 64>>,
    /// How often it had its role, and compared the whole state after that.
    compared: u32,
}

/// The program gives the state another value.
pub fn show(mode: Mode, level: u8) {
    STATE.store(mode as u32 | u32::from(level) << 8, Relaxed);
    NOW.set(&Light { mode, level }).unwrap();
}

fn random(from: &mut u32, below: u32) -> u32 {
    *from ^= *from << 13;
    *from ^= *from >> 17;
    *from ^= *from << 5;
    *from % below
}

/// What the program has set, apart from the package that is being tested.
fn state() -> Option<[u8; 2]> {
    Some((STATE.load(Relaxed) as u16).to_le_bytes())
}

/// The memory in use, and the most stack of the two threads of the device and of the phone.
fn memory() -> (usize, usize, [usize; 3]) {
    let mut stacks = [0; 3];
    for thread in (0..auris::MAX_THREADS).filter_map(info) {
        let names = ["main", "door", "phone"];
        if let Some(at) = names.iter().position(|name| *name == thread.name) {
            stacks[at] = thread.stack_used;
        }
    }
    let (in_use, reached) = memory::heap();
    (in_use, reached, stacks)
}

impl Phone {
    pub async fn goes_and_comes_back(&mut self) {
        let mut rng = SEED;
        let mut kept = Kept::default();
        let mut of_each = [0; ALL.len()];
        let mut first = None;
        let mut returns = 0;
        let begin = Instant::now();
        println!("{BREAKS} disconnects at all stages, and a whole return after each, seed {SEED}");
        println!("disconnects  seconds  heap in use  heap reached  stack of main, door, phone");
        for n in 1..=BREAKS {
            // In each block of nine, every stage comes once. Then the order changes.
            let at = (n - 1) as usize % ALL.len();
            let at = (at * 2 + (n as usize - 1) / ALL.len()) % ALL.len();
            of_each[at] += 1;
            self.quietly(ALL[at], &mut kept, &mut rng).await;
            // The connection has ended, so nothing may be on. The state says so too.
            assert_eq!(
                LIGHT.load(Relaxed),
                0,
                "the light is on after {:?}",
                ALL[at]
            );
            let before = kept.compared;
            self.quietly(At::Back, &mut kept, &mut rng).await;
            returns += u32::from(kept.compared == before + 1);
            let now = memory();
            // Every stage has been there twice.
            if n as usize == 2 * ALL.len() {
                first = Some(now);
            }
            if n.is_multiple_of((BREAKS / 10).max(1)) {
                let (in_use, reached, [main, door, phone]) = now;
                let seconds = begin.elapsed().as_secs();
                println!("{n:11}  {seconds:7}  {in_use:11}  {reached:12}  {main} {door} {phone}");
            }
        }
        for (at, n) in ALL.iter().zip(of_each) {
            println!("{at:?}: {n}");
        }
        println!(
            "{returns} whole returns, {} times the state was compared",
            kept.compared
        );
        check(
            "after each disconnect, the phone got its role and the right state",
            returns == BREAKS,
        );
        let first = first.expect("AURIS_BREAKS is at least 18");
        let last = memory();
        println!("after 18 {first:?}, after {BREAKS} {last:?}");
        check("the heap in use has not grown", last.0 <= first.0);
        check("the heap has not reached further", last.1 <= first.1);
        let grown = last.2.iter().zip(first.2).map(|(last, first)| last - first);
        // An interrupt can come at a deeper place than before.
        check(
            "no stack has grown by more than 512 bytes",
            grown.max() <= Some(512),
        );
    }

    async fn quietly(&mut self, at: At, kept: &mut Kept, rng: &mut u32) {
        let is_whole = self.meet(async |app| {
            if at == At::BeforeHello {
                return;
            }
            // Everything is refused before the proof.
            app.says_hello().await;
            for (kind, fields) in [
                ([2, 1], &[0; 8][..]),
                ([3, 1], &[1, 0xE8, 3]),
                ([0x40, 1], &[50, 0, 0]),
            ] {
                app.ask(kind, fields).await;
                assert_eq!(app.message().await[4], Reason::NotProved as u8);
            }
            if at == At::AfterWelcome {
                return;
            }
            kept.connections += 1;
            let mut proof = Proof::new(kept.connections);
            app.proves_part(&proof.first()).await;
            if at == At::InTheProof {
                Timer::after_micros(random(rng, 3_000).into()).await;
                return;
            }
            app.is_owner(&mut proof).await;
            if at == At::Proved {
                return;
            }
            let known = u64::from(kept.revision) << 32 | u64::from(kept.start);
            kept.is_whole = false;
            app.ask([2, 1], &known.to_le_bytes()).await;
            if at == At::InTheSync {
                Timer::after_micros(random(rng, 2_000).into()).await;
                return;
            }
            while !kept.is_whole {
                app.hears(kept).await;
            }
            assert_eq!(kept.light, state(), "the state after coming back");
            kept.compared += 1;
            // The lease of the last connection is worth nothing.
            app.ask([0x40, 1], &[50, 0, 0]).await;
            assert_eq!(app.message().await[4], Reason::NeedsLease as u8);
            if at == At::Back {
                return;
            }
            if at == At::AnOldCommand
                && let Some(old) = &kept.old
            {
                app.replay(old).await;
                return;
            }
            let time: u16 = if at == At::AfterTheLease { 100 } else { 2_000 };
            app.ask([3, 1], &[1, time as u8, (time >> 8) as u8]).await;
            assert_eq!(app.message().await[..2], [3, 129]);
            let level = 1 + random(rng, 100) as u8;
            kept.old = Some(app.ask_and_keep([0x40, 1], &[level, 0, 0]).await);
            if at == At::InACommand {
                Timer::after_micros(random(rng, 2_000).into()).await;
                return;
            }
            // The answer and the new state, in any order.
            app.hears(kept).await;
            app.hears(kept).await;
            assert_eq!((kept.light, LIGHT.load(Relaxed)), (state(), level.into()));
            if at == At::AfterTheLease {
                // `Ended` and the state again.
                app.hears(kept).await;
                app.hears(kept).await;
                assert_eq!((kept.light, LIGHT.load(Relaxed)), (state(), 0));
            }
        });
        // Only an old command ends it from the side of the device.
        let is_whole = is_whole.await;
        assert!(
            is_whole || at == At::AnOldCommand && kept.old.is_some(),
            "{at:?}"
        );
        LEFT.wait().await;
        // The program switches the light off in the same thread, right after that.
        Timer::after_millis(2).await;
        // Something happens while the phone is away.
        if random(rng, 3) == 0 {
            show(Mode::Blink, 0);
        }
    }
}
