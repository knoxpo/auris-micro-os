//! A clock that goes off at 22:00 and comes on at 7:00. Until something has told it the time, it stays on.
//! `auris monitor` does that by itself.
//!
//! `scripts/run.sh sleep-night 20 "--:--"`
#![no_std]
#![no_main]

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

use auris::{
    Duration, ThreadCx, clock, println,
    sleep::{self, Kept, Wake},
};

auris::board!();

/// Minutes that the device was on, since the battery was put in.
#[auris::kept]
static MINUTES: Kept<u32> = Kept::new();
static NOW: AtomicU32 = AtomicU32::new(0);

/// Runs before each sleep, for at most a second.
fn save(cx: &ThreadCx) {
    MINUTES.set(cx, &NOW.load(Relaxed));
}

/// Takes the time from the cable. That is for development: `auris ota sign` refuses it in a release.
#[auris::thread(priority = 2, stack = clock::STACK)]
fn cable(cx: ThreadCx) -> ! {
    clock::over_cable(cx)
}

#[auris::main(priority = 5, stack = 4096, threads = [cable])]
fn show(cx: ThreadCx) -> ! {
    let board = board::Board::take().expect("only this thread takes the board");
    NOW.store(MINUTES.get(&cx).unwrap_or(0), Relaxed);
    sleep::before(save);
    match sleep::woken() {
        Some(Wake::OnTime) => println!("good morning"),
        Some(Wake::Buttons(which)) if which.has(&board.button) => println!("who is up?"),
        _ => println!("hello"),
    }
    let mut button = board.button;
    let mut looks = 0;
    loop {
        if looks % 3000 == 0 {
            match clock::local() {
                Some(now) => println!("{:02}:{:02}", now.hour, now.minute),
                None => println!("--:--"),
            }
        }
        looks += 1;
        if looks % 3000 == 0 {
            NOW.fetch_add(1, Relaxed);
        }
        // A press counts as use, because somebody looks at the button.
        if button.poll(&cx).is_some() {
            println!("on for {} minutes", NOW.load(Relaxed));
        }
        cx.sleep(Duration::from_millis(20));
    }
}
