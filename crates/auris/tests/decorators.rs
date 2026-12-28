//! A program with decorators, compiled for this computer.
#![deny(unsafe_code, warnings)]

use auris::{CheckIn, Duration, Supervisor, Thread, ThreadCx};

/// The code of the decorator has a `STACK` too, which must not hide this one.
const STACK: usize = 2048;

static ALIVE: CheckIn = CheckIn::new("one", Duration::from_millis(500));
static SUPERVISOR: Supervisor = Supervisor::new(&[&ALIVE]);

#[auris::main(
    priority = 5,
    stack = STACK,
    threads = [inner::two, three, chosen, r#loop],
    supervisor = SUPERVISOR,
)]
fn one(_: ThreadCx) -> ! {
    never()
}

mod inner {
    #[auris::thread(priority = auris::Priority::MAX.level(), stack = super::STACK * 2)]
    pub fn two(_: auris::ThreadCx) -> ! {
        super::never()
    }

    pub mod deeper {
        #[auris::thread(priority = 1, stack = 1024)]
        pub(in super::super) fn three(_: auris::ThreadCx) -> ! {
            super::super::never()
        }
    }
}
use inner::deeper::three;

#[auris::thread(priority = 2, stack = 1024)]
#[cfg(test)]
fn chosen(_: ThreadCx) -> ! {
    never()
}
// Neither this function nor its type may be left, or there would be two of them.
#[auris::thread(priority = 3, stack = 1024)]
#[cfg(not(test))]
fn chosen(_: ThreadCx) -> ! {
    never()
}

#[auris::thread(priority = 4, stack = 1024)]
fn r#loop(_: ThreadCx) -> ! {
    never()
}

#[auris::main(priority = 1, stack = 1024)]
#[cfg(not(test))]
fn another_main(_: ThreadCx) -> ! {
    never()
}

fn never() -> ! {
    unreachable!("the kernel never starts here")
}

#[test]
#[allow(unsafe_code)]
fn the_port_finds_main_first_and_then_the_list() {
    unsafe extern "Rust" {
        static AURIS_APP_THREADS: &'static [&'static Thread];
        static AURIS_APP_SUPERVISOR: Option<&'static Supervisor>;
    }
    // SAFETY: the decorator of main defines both with these types.
    let (threads, supervisor) = unsafe { (AURIS_APP_THREADS, AURIS_APP_SUPERVISOR) };
    let expected = [
        one::THREAD,
        inner::two::THREAD,
        inner::deeper::three::THREAD,
        chosen::THREAD,
        r#loop::THREAD,
    ];
    assert_eq!(threads.len(), expected.len());
    for (found, expected) in threads.iter().zip(expected) {
        assert!(std::ptr::eq(*found, expected));
    }
    assert!(std::ptr::eq(supervisor.unwrap(), &SUPERVISOR));
}
