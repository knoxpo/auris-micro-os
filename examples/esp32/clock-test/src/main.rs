//! The time of day: unknown at first, then set over the cable, by a stand-in for a network, and by sources that
//! are wrong. Then it goes on through a restart, a crash and sleep.
//!
//! `scripts/clock_test.sh` runs it, plays the computer at the other end of the cable, and compares.
#![no_std]
#![no_main]

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use auris::{
    Duration, ThreadCx,
    clock::{self, Reading, Refused, Source, Utc, Zone},
    println,
};
use auris_chip_esp32::sleep as chip;

mod connection;
use connection::{connect, disconnect};

auris::board!();

#[cfg(feature = "shell")]
#[auris::thread(priority = 2, stack = auris::shell::STACK)]
fn cable(cx: ThreadCx) -> ! {
    const ACCESS: auris::shell::Access = auris::shell::Access::new("clock-test", &[]);
    auris::shell::over_cable(cx, &ACCESS, auris::shell::commands![])
}

#[cfg(not(feature = "shell"))]
#[auris::thread(priority = 2, stack = clock::STACK)]
fn cable(cx: ThreadCx) -> ! {
    clock::over_cable(cx)
}

static FAILED: AtomicBool = AtomicBool::new(false);

fn check(passed: bool, name: &str) {
    println!("{} {name}", if passed { "pass" } else { "FAIL" });
    if !passed {
        FAILED.store(true, Relaxed);
    }
}

/// How late a wait ended at most, in microseconds, how many ended early, and how many there were.
static WORST: AtomicU32 = AtomicU32::new(0);
static EARLY: AtomicU32 = AtomicU32::new(0);
static WAITS: AtomicU32 = AtomicU32::new(0);

/// It waits all the time, while others set the clock.
#[auris::thread(priority = 7, stack = 2048)]
fn waits(cx: ThreadCx) -> ! {
    loop {
        let until = cx.now() + Duration::from_millis(20);
        cx.sleep_until(until);
        let now = cx.now();
        if now < until {
            EARLY.fetch_add(1, Relaxed);
        } else {
            WORST.fetch_max((now - until).as_micros() as u32, Relaxed);
        }
        WAITS.fetch_add(1, Relaxed);
    }
}

const HOUR_MS: u64 = 3_600_000;

fn moved(utc: Utc, by_ms: i64) -> Utc {
    Utc::from_millis(utc.as_millis().strict_add_signed(by_ms))
}

fn is_near(utc: Utc, within_ms: u64) -> bool {
    clock::now().is_some_and(|now| now.as_millis().abs_diff(utc.as_millis()) < within_ms)
}

fn sources(cx: &ThreadCx) {
    let source = || clock::state().map(|state| state.source);
    let now = || clock::now().expect("it was set");
    check(
        source() == Some(Source::Computer),
        "the computer has set it",
    );
    check(clock::changed().is_none(), "the first time is no jump");

    connect(cx, false, moved(now(), HOUR_MS as i64));
    check(
        source() == Some(Source::Computer),
        "who proves nothing changes nothing",
    );
    connect(cx, true, moved(now(), 300));
    check(
        source() == Some(Source::Computer),
        "a network that agrees changes nothing",
    );
    disconnect(cx);

    let before = now();
    let offer = |utc, source| {
        clock::offer(Reading {
            utc,
            taken: cx.now(),
            within: Duration::from_millis(1000),
            source,
        })
    };
    let later = moved(now(), HOUR_MS as i64);
    check(
        offer(later, Source::ClockPart) == Err(Refused::Disagrees),
        "a clock part that disagrees does not win",
    );
    check(
        offer(Utc::from_millis(5), Source::Computer) == Err(Refused::OutOfRange),
        "nobody can set 1970",
    );
    check(is_near(before, 1000), "the time is still the same");

    connect(cx, true, moved(now(), HOUR_MS as i64));
    let jump = clock::changed();
    println!("     {jump:?}");
    let by_an_hour = jump.is_some_and(|jump| {
        let by = jump.to.as_millis().abs_diff(jump.from.as_millis());
        by.abs_diff(HOUR_MS) < 1000 && jump.source == Source::Network
    });
    check(by_an_hour, "a network an hour ahead is a jump");
    check(clock::changed().is_none(), "the program hears of it once");
    // The network says it again while it is connected.
    cx.sleep(Duration::from_millis(3200));
    check(
        clock::changed().is_none(),
        "the same time once more is no jump",
    );
    disconnect(cx);
    let back = offer(moved(now(), -(HOUR_MS as i64)), Source::Program);
    check(
        back == Err(Refused::Disagrees),
        "the program cannot turn it back",
    );
    connect(cx, true, moved(now(), -(HOUR_MS as i64)));
    disconnect(cx);
    check(clock::changed().is_some(), "a network can");
    check(is_near(moved(before, 3600), 3000), "and it is right again");
}

fn zones() {
    let Some(utc) = clock::now() else { return };
    let berlin = clock::local().expect("auris.toml has a zone");
    clock::set_zone(const { Zone::new("IST-5:30") });
    let india = clock::local().expect("there is a zone");
    println!("     {utc}, {berlin} in Berlin, {india} in India");
    let minutes = |local: clock::Local| u32::from(local.hour) * 60 + u32::from(local.minute);
    let between = (minutes(india) + 1440 - minutes(berlin)) % 1440;
    // Summer time in Berlin is an hour less away. The minute can change in between.
    check(
        (210..=211).contains(&between) || (270..=271).contains(&between),
        "another zone",
    );
    clock::set_zone(const { Zone::new("CET-1CEST,M3.5.0,M10.5.0/3") });
}

fn line() {
    let (now, state) = (clock::now(), clock::state());
    let ticks = chip::ticks();
    let (Some(now), Some(state)) = (now, state) else {
        println!("clock unknown, ticks {ticks}");
        return;
    };
    println!(
        "clock {} ms, ticks {ticks}, within {} ms, {:?}",
        now.as_millis(),
        state.within.as_micros() / 1000,
        state.source
    );
}

#[auris::main(priority = 5, stack = 6144, threads = [cable, waits, connection::connection])]
fn test(cx: ThreadCx) -> ! {
    // Before the board, so that nothing has asked for the time yet.
    let early = cx.now();
    #[cfg(feature = "sleep")]
    {
        static LIGHT: auris_start_esp32::sleep::Settings = auris_start_esp32::sleep::Settings {
            wake_every: 0,
            high: 0,
            low: 0,
            keep: 0,
            buttons_high: 0,
            buttons_low: 0,
            light: true,
            light_when_off: true,
            after: 0,
            timed_wake_is_use: true,
        };
        auris_start_esp32::sleep::set_up(&LIGHT);
    }
    let _board = board::Board::take().expect("only this thread takes the board");
    let was_known = clock::now().is_some();
    println!(
        "\nclock test, the time is {}",
        if was_known { "known" } else { "unknown" }
    );
    line();
    if !was_known {
        check(
            clock::local().is_none() && clock::state().is_none() && clock::at(early).is_none(),
            "nothing says a time",
        );
        while clock::now().is_none() {
            cx.sleep(Duration::from_millis(100));
        }
        // The time over the cable comes in parts of a second, and the thread above wakes at any of them.
        let since = (cx.now() - early).as_micros() / 1000;
        let start = clock::at(early).map(|utc| moved(utc, since as i64));
        check(
            start.is_some_and(|utc| is_near(utc, 100)),
            "a moment before gets its time",
        );
        // While that thread waits, everything sets the clock.
        let waited = WAITS.load(Relaxed);
        sources(&cx);
        zones();
        let waits = WAITS.load(Relaxed) - waited;
        let worst = WORST.load(Relaxed);
        // `clock_test.py` knows how late is too late, because it knows what the program runs on.
        println!("     {waits} waits, at most {worst} us late");
        check(
            waits > 100 && EARLY.load(Relaxed) == 0,
            "no wait ended early while the clock was set",
        );
        println!(
            "clock tests done, {}",
            if FAILED.load(Relaxed) {
                "FAILED"
            } else {
                "all passed"
            }
        );
    }
    #[cfg(feature = "shell")]
    let mut turns = 0;
    loop {
        line();
        cx.sleep(Duration::from_millis(1000));
        // The second start crashes, so nothing says goodbye to the clock.
        #[cfg(feature = "shell")]
        {
            turns += 1;
            if was_known && auris::crash_record(&cx, 0).is_none() {
                match turns {
                    // The next start has to know this, although nobody said goodbye.
                    2 => {
                        let now = clock::now().expect("it was known");
                        connect(&cx, true, moved(now, HOUR_MS as i64));
                        disconnect(&cx);
                    }
                    3 => panic!("made for this test"),
                    _ => {}
                }
            }
        }
        // Without the shell, it sleeps as soon as nothing came over the cable for a while.
        #[cfg(feature = "sleep")]
        {
            let slept = auris_start_esp32::light::asleep().slept / 1000;
            println!("     slept {slept} ms");
            // The first start shows light sleep before that.
            if was_known || slept > 5_000 {
                auris::sleep::wake_in(Duration::from_millis(4000));
                let Err(why) = auris::sleep::deep(&cx);
                println!("     awake because of {why:?}");
            }
        }
    }
}
