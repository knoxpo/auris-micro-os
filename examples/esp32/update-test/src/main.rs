//! Takes signed updates over the cable, and prints text on the same line all the time. A supervisor
//! watches the thread that prints, and tests each new version before it stays.
//! `scripts/update_test.sh` runs the whole way: a build, a key, a signature and the transfer.
#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use auris::{
    CheckIn, Duration, MAX_THREADS, Supervisor, ThreadCx, info, println,
    update::{self, Epoch, NotReady, Product},
};

const PRODUCT: Product = Product {
    name: "update-test",
    board_revision: 1,
    epoch: Epoch::new(EPOCH),
    keys: &[(1, *include_bytes!(concat!(env!("OUT_DIR"), "/key.pub")))],
};
const NAME: &str = if cfg!(feature = "broken") {
    "broken"
} else if cfg!(feature = "failing") {
    "failing"
} else if cfg!(feature = "old-epoch") {
    "old-epoch"
} else if cfg!(feature = "loud") {
    "loud"
} else if cfg!(feature = "second") {
    "second"
} else {
    "first"
};

/// `AURIS_UPDATE_EPOCH` replaces it.
const EPOCH: u32 = if let Some(number) = option_env!("AURIS_UPDATE_EPOCH") {
    match u32::from_str_radix(number, 10) {
        Ok(number) => number,
        Err(_) => panic!("AURIS_UPDATE_EPOCH is no number"),
    }
} else if cfg!(any(feature = "broken", feature = "failing")) {
    3
} else if cfg!(any(feature = "second", feature = "loud")) {
    2
} else {
    1
};

/// `text` is the least urgent thread, so every pause that an update takes from it shows here.
static ALIVE: CheckIn = CheckIn::new("text", Duration::from_millis(2000));
static SUPERVISOR: Supervisor = Supervisor::new(&[&ALIVE]).self_test(&[("text", prints)]);

static LINES: AtomicU32 = AtomicU32::new(0);

/// The self-test. One version never passes it, and does nothing else wrong.
fn prints() -> bool {
    !cfg!(feature = "failing") && LINES.load(Relaxed) >= 10
}

#[auris::thread(priority = 3, stack = update::STACK)]
fn updates(cx: ThreadCx) -> ! {
    #[cfg(feature = "shell")]
    {
        const ACCESS: auris::shell::Access = auris::shell::Access {
            product: PRODUCT.name,
            // The second is the key of the updates, which no program should name here. The shell refuses it.
            keys: &[
                (
                    2,
                    *include_bytes!(concat!(env!("OUT_DIR"), "/shell-key.pub")),
                ),
                PRODUCT.keys[0],
            ],
        };
        #[cfg(feature = "pretend-noise")]
        // The emulator has no noise source, so nobody could sign in there.
        auris_chip_esp32::random::pretend_noise();
        update::with_shell(cx, &PRODUCT, ready, &ACCESS, auris::shell::commands![])
    }
    #[cfg(not(feature = "shell"))]
    update::over_cable(cx, &PRODUCT, ready)
}

/// Milliseconds since the start.
static NOW: AtomicU32 = AtomicU32::new(0);

/// The first version says no at the first offer, three times during the transfer, and for ten seconds
/// before the restart. That comes 1.5 s after the last part, so it is the first question that comes
/// more than one second after a yes.
fn ready() -> Result<(), NotReady> {
    static QUESTIONS: AtomicU32 = AtomicU32::new(0);
    /// 0 after a no.
    static LAST_YES: AtomicU32 = AtomicU32::new(0);
    static NOT_BEFORE: AtomicU32 = AtomicU32::new(0);
    if NAME != "first" {
        return Ok(());
    }
    let now = NOW.load(Relaxed);
    let last_yes = LAST_YES.swap(0, Relaxed);
    match QUESTIONS.fetch_add(1, Relaxed) {
        0 => return Err(NotReady::Busy),
        20..23 => return Err(NotReady::OutputActive),
        23.. if last_yes != 0 && now - last_yes > 1000 => {
            println!("update test: no restart for 10 s");
            NOT_BEFORE.store(now + 10_000, Relaxed);
        }
        _ => {}
    }
    if now < NOT_BEFORE.load(Relaxed) {
        return Err(NotReady::Busy);
    }
    LAST_YES.store(now, Relaxed);
    Ok(())
}

/// Never sleeps, so updates have to work beside a program that is always busy.
///
/// How often it worked between two lines shows how much time it got.
#[auris::main(priority = 1, stack = 4096, threads = [updates], supervisor = SUPERVISOR)]
fn text(cx: ThreadCx) -> ! {
    let mut next = cx.now();
    let mut stack_used = 0;
    let mut worked = 0;
    loop {
        ALIVE.check_in(&cx);
        NOW.store((cx.now().as_micros() / 1000) as u32, Relaxed);
        if !cfg!(feature = "loud") && cx.now() < next {
            work();
            worked += 1;
            continue;
        }
        println!("update test: the {NAME} program runs, worked {worked} times");
        LINES.fetch_add(1, Relaxed);
        worked = 0;
        next += Duration::from_millis(200);
        let updates = (0..MAX_THREADS).filter_map(info);
        let used = updates
            .filter(|t| t.name == "updates")
            .map(|t| t.stack_used);
        let used = used.max().unwrap_or(0);
        if used > stack_used {
            println!("update test: the updates used {used} bytes of stack");
            stack_used = used;
        }
        if cfg!(feature = "broken") && next.as_micros() > 2_000_000 {
            panic!("this version is broken on purpose");
        }
    }
}

/// Takes about 1 ms.
fn work() {
    for i in 0..50_000u32 {
        core::hint::black_box(i);
    }
}
