//! Sleep by itself: after a time without use, at a time of day, and three nights in which the device goes off and
//! comes on, while the clock is moved forward and back.
//!
//! `scripts/schedule_test.sh` runs it, and compares the nights with the clock of the computer. A night takes one
//! minute here. With the feature `timed-wake` it runs other tests: a wake-up by time that is not use. In the emulator, waiting takes the place of light sleep, and a restart that of deep sleep.
#![no_std]
#![no_main]

use core::{
    ops::Range,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use auris::{
    CheckIn, Duration, Supervisor, ThreadCx,
    clock::{self, Change, Reading, Source, TimeOfDay, Utc},
    println,
    shell::{self, Access},
    sleep::{self, Kept, StaysAwake, Wake, WrongSetting},
};
use auris_chip_esp32::{
    console::Console,
    cpu,
    flash::running_slot,
    pin::{Pin, Pull},
    sleep as chip, timer,
};
use auris_kernel::{MAX_THREADS, info, processor_time};
use auris_start_esp32::{
    light::{asleep, long_sleeps},
    sleep::{Settings, set_up},
};

auris::board!();

/// The pin of the button in the board file.
const BUTTON: Pin = Pin::new(32).unwrap();
/// `after` and `wake_every` in auris.toml.
const AFTER_MS: u64 = 10_000;
const EVERY_MS: u64 = 45_000;
/// Of the slow clock, about.
const TICKS_PER_MS: u64 = 150;

/// The limit is far shorter than the long sleeps. The supervisor must not count them.
static HEART: CheckIn = CheckIn::new("heart", Duration::from_millis(1_500));
static SUPERVISOR: Supervisor = Supervisor::new(&[&HEART]);

#[auris::thread(priority = 6, stack = 2048)]
fn heart(cx: ThreadCx) -> ! {
    loop {
        HEART.check_in(&cx);
        cx.sleep(Duration::from_millis(500));
    }
}

#[auris::thread(priority = 2, stack = shell::STACK)]
fn console(cx: ThreadCx) -> ! {
    const ACCESS: Access = Access::new("schedule-test", &[]);
    shell::over_cable(cx, &ACCESS, shell::commands![])
}

#[derive(Clone, Copy, Debug, PartialEq, Kept)]
struct Progress {
    /// How many nights are over.
    nights: u32,
    /// After them, a pin has woken it from deep sleep.
    by_pin: bool,
    failed: bool,
}
#[auris::kept]
static PROGRESS: Kept<Progress> = Kept::new();

/// What `asleep_soon` left right before the last sleep.
#[derive(Clone, Copy, Debug, Kept)]
struct Before {
    times: u32,
    /// On the wall, in milliseconds of the day.
    wall: u32,
    ticks: u64,
    /// Since the start.
    ms: u32,
}
#[auris::kept]
static BEFORE: Kept<Before> = Kept::new();
static BEFORE_RUNS: AtomicU32 = AtomicU32::new(0);

fn asleep_soon(cx: &ThreadCx) {
    let times = BEFORE_RUNS.fetch_add(1, Relaxed) + 1;
    let (wall, ticks) = (wall_ms(), chip::ticks());
    BEFORE.set(
        cx,
        &Before {
            times,
            wall,
            ticks,
            ms: now_ms(),
        },
    );
    println!("     before sleep {times}, at {wall}, slow clock {ticks}");
    if !matches!(sleep::now(cx), Err(StaysAwake::Lock("before"))) {
        println!("FAIL no sleep begins inside of `sleep::before`");
    }
}

/// Since the start.
fn now_ms() -> u32 {
    (timer::now() / 1000) as u32
}

/// Of the day in Berlin, in winter.
fn wall_ms() -> u32 {
    let now = clock::now().map_or(0, Utc::as_millis);
    ((now + 3_600_000) % 86_400_000) as u32
}

const fn at(hour: u32, minute: u32, second: u32) -> u32 {
    (hour * 3600 + minute * 60 + second) * 1000
}

struct Test<'a> {
    cx: &'a ThreadCx,
    progress: Progress,
}

impl Test<'_> {
    fn check(&mut self, passed: bool, name: &str) {
        println!("{} {name}", if passed { "pass" } else { "FAIL" });
        if !passed {
            self.progress.failed = true;
            PROGRESS.set(self.cx, &self.progress);
        }
    }

    /// Sets the time, some days from the 10th of January 2027.
    fn set(&self, day: i64, wall_ms: u32) -> Option<Change> {
        // That day at midnight in Berlin.
        const BEGIN: i64 = 1_799_535_600_000;
        let change = clock::offer(Reading {
            utc: Utc::from_millis((BEGIN + day * 86_400_000) as u64 + u64::from(wall_ms)),
            taken: self.cx.now(),
            within: Duration::from_millis(100),
            source: Source::Network,
        });
        change.ok()
    }

    /// Sets the time so that the clock shows `then` in about 25 seconds, and no step of `wake_every` is near. After a
    /// step the device stays awake for the time without use, and it should be asleep again by then.
    fn set_before(&self, day: i64, then: u32) {
        let now = self.cx.now().as_micros() / 1000;
        let mut wait = 25_000;
        while !(AFTER_MS + 3_000..EVERY_MS - 8_000).contains(&((now + wait) % EVERY_MS)) {
            wait += 1_000;
        }
        self.set(day, then - wait as u32);
    }

    /// Waits until the device slept light through the waits of this thread, for at most `ms`. Returns how long that
    /// took in milliseconds, with the sleep, or `None`.
    fn sleeps_within(&self, ms: u64) -> Option<u64> {
        // `asleep_soon` runs before the sleep, and this thread can look between the two.
        let (sleeps, start) = (long_sleeps(), self.cx.now());
        loop {
            // Longer than the sleep, and it still ends with it.
            self.cx.sleep(Duration::from_millis(200));
            let took = (self.cx.now() - start).as_micros() / 1000;
            if long_sleeps() != sleeps {
                return Some(took);
            }
            if took > ms {
                return None;
            }
        }
    }

    fn wrong_settings(&mut self) {
        let after = |ms| sleep::set_after(Some(Duration::from_millis(ms)));
        let time = TimeOfDay::new;
        let nine: [TimeOfDay; 9] = core::array::from_fn(|hour| time(hour as u8, 0));
        let wrong = [
            after(9_999),
            after(86_400_001),
            sleep::set_wake_at(&nine),
            sleep::set_wake_at(&[time(5, 0), time(5, 0)]),
            sleep::set_wake_at(&[time(22, 0)]),
            sleep::set_off(Some((time(11, 0), time(13, 0)))),
        ];
        use WrongSetting::{OutOfRange, TooMany, Twice, WhileOff};
        let expected = [OutOfRange, OutOfRange, TooMany, Twice, WhileOff, WhileOff];
        self.check(
            wrong == expected.map(Err),
            "wrong settings are refused while it runs",
        );
    }

    fn by_itself(&mut self) {
        self.check(sleep::woken().is_none(), "power on is no wake-up");
        self.check(
            clock::now().is_none(),
            "nobody has told it the time at first",
        );
        self.wrong_settings();

        // Without the time. It sleeps after 10 s, and the step at 45 s wakes it.
        let (ticks, slept) = (chip::ticks(), asleep().slept);
        let took = self.sleeps_within(50_000);
        let now = timer::now() / 1000;
        println!("     it was awake again {now} ms after the start, {took:?}");
        self.check(
            took.is_some() && now.abs_diff(EVERY_MS) < 1_000,
            "it slept until the step of wake_every",
        );
        self.check(
            sleep::woken() == Some(Wake::Time),
            "and says that the time woke it",
        );
        let by_ticks = (chip::ticks() - ticks) / TICKS_PER_MS;
        println!("     {by_ticks} ms by the slow clock, if it has 150 kHz");
        let slept = (asleep().slept - slept) / 1000;
        self.check(slept > 30_000, "that was a long sleep");
        // The thread of the system that asked for it did nothing meanwhile.
        let ran = (0..MAX_THREADS)
            .find(|&i| info(i).is_some_and(|thread| thread.name == "auris sleep"))
            .map(processor_time);
        println!("     {ran:?} us of processor time for the thread that sleeps");
        self.check(
            ran.is_some_and(|us| us < 1_000_000),
            "a long sleep is not its processor time",
        );
        let before = BEFORE.get(self.cx);
        self.check(
            before.is_some_and(|before| before.times == 1),
            "`sleep::before` ran once before it",
        );

        // Use, and then a lock, for longer than those 10 s.
        for _ in 0..4 {
            sleep::used();
            self.cx.sleep(Duration::from_millis(4_000));
        }
        self.check(
            BEFORE_RUNS.load(Relaxed) == 1,
            "it does not sleep while it is used",
        );
        let awake = sleep::stay_awake("calibration", Duration::from_millis(60_000));
        let other = sleep::stay_awake("another", Duration::from_millis(60_000));
        self.check(
            self.sleeps_within(12_000).is_none(),
            "nor while a lock is held",
        );
        // The script looks for a line with each name.
        drop(awake);
        self.check(
            self.sleeps_within(3_000).is_none(),
            "nor while the second one is still held",
        );
        drop(other);
        self.check(
            self.sleeps_within(EVERY_MS).is_some(),
            "it sleeps after the lock",
        );

        BUTTON.set_pull(Pull::Up);
        self.cx.sleep(Duration::from_millis(5));
        if !BUTTON.read() {
            println!("skip a pressed button: this chip has no resistors inside");
        } else {
            let runs = BEFORE_RUNS.load(Relaxed);
            self.cx.sleep(Duration::from_millis(AFTER_MS + 3_000));
            self.check(
                BEFORE_RUNS.load(Relaxed) == runs,
                "a pressed button keeps it awake",
            );
        }
        BUTTON.set_pull(Pull::Down);
    }

    /// Sleeps again and again for a minute. Returns how often it woke within two seconds of this time.
    fn wake_ups_at(&self, wall: u32) -> u32 {
        let start = self.cx.now();
        let mut count = 0;
        while (self.cx.now() - start).as_micros() < 60_000_000 {
            if self.sleeps_within(20_000).is_some() {
                let now = wall_ms();
                println!(
                    "     awake at {} s of the day, by {:?}",
                    now / 1000,
                    sleep::woken()
                );
                count += u32::from(now.abs_diff(wall) < 2_000);
            }
        }
        count
    }

    /// Nobody has told it the time yet. Now somebody does right before noon, and noon comes while it is awake.
    fn first_time(&mut self) {
        // So that the next step of wake_every is far away when it sleeps.
        while self.cx.now().as_micros() / 1000 % EVERY_MS > 15_000 {
            self.cx.sleep(Duration::from_millis(200));
        }
        let change = self.set(-1, at(11, 59, 55));
        let slept = self.sleeps_within(EVERY_MS);
        println!("     {change:?}, {slept:?}");
        self.check(
            change == Some(Change::First) && slept.is_some_and(|ms| ms < 14_000),
            "a noon right after the time was set for the first time is not lost",
        );
    }

    fn at_noon(&mut self) {
        const NOON: u32 = at(12, 0, 0);
        self.set_before(0, NOON);
        self.check(self.wake_ups_at(NOON) == 1, "it wakes at noon");
        self.set_before(0, NOON);
        self.check(
            self.wake_ups_at(NOON) == 0,
            "the clock goes back, and noon does not come again",
        );
        // The third day from then, so two of them were passed, and one runs.
        self.set(2, at(13, 0, 0));
        let slept = self.sleeps_within(20_000);
        println!("     {slept:?}, {} missed", sleep::missed());
        self.check(
            slept.is_some_and(|ms| ms < 14_000) && sleep::missed() >= 1,
            "after a jump over two noons, it wakes at once, and says that one was missed",
        );
    }

    /// The device should go off now. This start of the program ends here.
    fn goes_off(&mut self) {
        println!("     restarting");
        PROGRESS.set(self.cx, &self.progress);
        for _ in 0..90 {
            self.cx.sleep(Duration::from_millis(1_000));
        }
        self.check(false, "it goes off within 90 s");
    }

    fn morning(&mut self) {
        let wall = wall_ms();
        println!("     {:?}, {wall} ms of the day", sleep::woken());
        self.check(
            sleep::woken() == Some(Wake::OnTime),
            "it comes on by itself",
        );
        self.check(wall.abs_diff(at(22, 1, 0)) < 3_000, "at 22:01");
        let before = BEFORE.get(self.cx);
        let went = before.map_or(0, |before| before.wall);
        let ms = before.map_or(0, |before| (chip::ticks() - before.ticks) / TICKS_PER_MS);
        println!("     it went off at {went} ms of the day, {ms} ms ago by the slow clock");
        // The third time, the clock jumps to 22:00:05, and the time without use has to pass first.
        let expected = match self.progress.nights {
            2 => at(22, 0, 5) + AFTER_MS as u32,
            _ => at(22, 0, 0),
        };
        self.check(
            (expected..expected + 3_000).contains(&went),
            "it went off when it should",
        );
        self.progress.nights += 1;
        PROGRESS.set(self.cx, &self.progress);
    }

    /// Back into the night that just ended. If it went off again, there would be another start.
    fn back_a_little(&mut self, day: i64) {
        self.set(day, at(22, 0, 30));
        let start = self.cx.now();
        while (self.cx.now() - start).as_micros() < 45_000_000 {
            self.cx.sleep(Duration::from_millis(500));
        }
        println!("     {} ms of the day", wall_ms());
        self.check(
            wall_ms() > at(22, 1, 0) && sleep::woken() != Some(Wake::OnTime),
            "the clock goes back a little, and it stays on and does not come on twice",
        );
    }

    /// Deep sleep that a pin ends. The pin has its level already, and Auris refuses to sleep then, so this goes
    /// around it.
    fn by_pin(&mut self) {
        println!("     restarting");
        self.progress.by_pin = true;
        PROGRESS.set(self.cx, &self.progress);
        Console::flush();
        BUTTON.set_pull(Pull::Up);
        self.cx.sleep(Duration::from_millis(5));
        let sleep = chip::Sleep {
            slot: running_slot().expect("this program runs from a slot"),
            // If the pin does not do it. In the emulator, no time means that a pin did.
            alarm: (!cfg!(feature = "pretended-sleep"))
                .then(|| chip::ticks() + 5_000 * TICKS_PER_MS),
            ways: chip::Ways::new(1 << BUTTON.number(), 0).expect("one pin"),
            keep: 0,
        };
        // SAFETY: interrupts are masked, and this program writes no flash and has no radio.
        cpu::masked(|| unsafe { chip::enter(sleep) })
    }

    /// The chip has one register for the cause, and each light sleep writes a new one there.
    fn still_knows(&mut self) {
        let (woken, times) = (sleep::woken(), asleep().times);
        self.check(
            matches!(woken, Some(Wake::Buttons(_))),
            "a pin woke it from deep sleep",
        );
        self.cx.sleep(Duration::from_millis(3_000));
        println!("     {woken:?}, then {:?}", sleep::woken());
        self.check(
            asleep().times > times && sleep::woken() == woken,
            "and it still knows that after some light sleeps",
        );
    }

    /// The setting `timed_wake_is_use = false`, in light sleep and then in deep sleep. `nights` counts the starts.
    fn timed_wake(&mut self) {
        const STEP_MS: u32 = 14_000;
        const LIGHT: Settings = Settings {
            wake_every: STEP_MS as u64 * 1000,
            high: 0,
            low: 0,
            keep: 0,
            buttons_high: 0,
            buttons_low: 0,
            light: true,
            light_when_off: true,
            after: AFTER_MS as u32,
            timed_wake_is_use: false,
        };
        static IN_LIGHT: Settings = LIGHT;
        static IN_DEEP: Settings = Settings {
            light: false,
            ..LIGHT
        };
        const SHORT: Range<u32> = 1_000..3_500;
        const WHOLE: Range<u32> = AFTER_MS as u32..AFTER_MS as u32 + 2_500;
        set_up(if self.progress.nights == 0 {
            &IN_LIGHT
        } else {
            &IN_DEEP
        });
        // When it fell asleep, in milliseconds since the start.
        let slept_at = |test: &Self| BEFORE.get(test.cx).map_or(0, |before| before.ms);
        match self.progress.nights {
            0 => {
                let mut step = 0;
                for (name, range) in [
                    ("the start is use", WHOLE),
                    ("a wake-up by time is not", SHORT),
                    ("use after such a wake-up counts", WHOLE),
                    ("a lock after one counts", 5_000..7_000),
                    ("and the next one is short again", SHORT),
                ] {
                    let lock = match step {
                        2 => {
                            sleep::used();
                            None
                        }
                        3 => Some(sleep::stay_awake("work", Duration::from_millis(9_000))),
                        _ => None,
                    };
                    if let Some(lock) = lock {
                        self.cx.sleep(Duration::from_millis(5_000));
                        drop(lock);
                    }
                    let slept = self.sleeps_within(u64::from(STEP_MS) + 5_000).is_some();
                    let awake = slept_at(self).wrapping_sub(step * STEP_MS);
                    println!("     awake for {awake} ms, then {:?}", sleep::woken());
                    self.check(
                        slept && range.contains(&awake) && sleep::woken() == Some(Wake::Time),
                        name,
                    );
                    step += 1;
                }
            }
            1 => self.check(sleep::woken() == Some(Wake::Time), "the time woke it"),
            2 => {
                let awake = slept_at(self);
                println!("     awake for {awake} ms");
                self.check(
                    SHORT.contains(&awake),
                    "a wake-up by time from deep sleep is not use",
                );
            }
            _ => {
                let awake = slept_at(self);
                println!("     awake for {awake} ms");
                self.check(WHOLE.contains(&awake), "and use after it counts");
                println!(
                    "timed wake tests done, {}",
                    if self.progress.failed {
                        "FAILED"
                    } else {
                        "all passed"
                    }
                );
                return;
            }
        }
        set_up(&IN_DEEP);
        if self.progress.nights == 2 {
            sleep::used();
        }
        self.progress.nights += 1;
        self.goes_off();
    }

    fn run(&mut self) {
        if cfg!(feature = "timed-wake") {
            return self.timed_wake();
        }
        match self.progress.nights {
            0 if sleep::woken().is_none() => {
                self.by_itself();
                self.first_time();
                self.at_noon();
                self.set_before(3, at(22, 0, 0));
                self.goes_off();
            }
            0 => {
                self.morning();
                self.back_a_little(3);
                // Almost a day forward.
                self.set_before(4, at(22, 0, 0));
                self.goes_off();
            }
            1 => {
                self.morning();
                // Longer without use than it may be, so that only the jump keeps it on.
                let awake = sleep::stay_awake("jump", Duration::from_millis(30_000));
                self.cx.sleep(Duration::from_millis(AFTER_MS + 2_000));
                self.set(5, at(22, 0, 5));
                drop(awake);
                self.goes_off();
            }
            2 => {
                self.morning();
                self.by_pin();
            }
            3 if self.progress.by_pin => {
                self.still_knows();
                self.progress.by_pin = false;
                PROGRESS.set(self.cx, &self.progress);
                println!(
                    "schedule tests done, {}",
                    if self.progress.failed {
                        "FAILED"
                    } else {
                        "all passed"
                    }
                );
                if cfg!(feature = "night") {
                    let night = Some((TimeOfDay::new(22, 0), TimeOfDay::new(6, 0)));
                    self.check(sleep::set_off(night).is_ok(), "a night of 8 hours is set");
                    self.set_before(6, at(22, 0, 0));
                    self.goes_off();
                }
            }
            _ => println!(
                "the long night is over: {:?}, {} ms of the day",
                sleep::woken(),
                wall_ms()
            ),
        }
    }
}

#[auris::main(priority = 5, stack = 8192, threads = [heart, console], supervisor = SUPERVISOR)]
fn test(cx: ThreadCx) -> ! {
    let progress = PROGRESS.get(&cx).unwrap_or(Progress {
        nights: 0,
        by_pin: false,
        failed: false,
    });
    let _board = board::Board::take().expect("only this thread takes the board");
    println!(
        "     start after {} nights, slow clock {}",
        progress.nights,
        chip::ticks()
    );
    sleep::before(asleep_soon);
    let mut test = Test { cx: &cx, progress };
    test.run();
    // For somebody who asks over the cable. The wait is longer than the time without use.
    loop {
        cx.sleep(Duration::from_millis(15_000));
        println!(
            "awake {} ms after the start, {} long sleeps, by {:?}",
            timer::now() / 1000,
            BEFORE_RUNS.load(Relaxed),
            sleep::woken()
        );
    }
}
