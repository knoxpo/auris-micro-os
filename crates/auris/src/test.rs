//! For a test of a project: a whole program in `tests/`, which `auris test` builds, puts on the board
//! and reads.
//!
//! ```ignore
//! use auris::{ThreadCx, test};
//!
//! #[auris::main(priority = 5, stack = 4096)]
//! fn main(cx: ThreadCx) -> ! {
//!     test::check(1 + 1 == 2, "adds");
//!     test::skip("sensor", "no sensor on this board");
//!     test::done()
//! }
//! ```
//!
//! Each call prints one line: `pass <name>`, `FAIL <name>` or `skip <name>: <why>`. A name is one line
//! of text. `auris test` compares the lines with the counts of [`done`], so a lost line shows.

use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

static PASSED: AtomicU32 = AtomicU32::new(0);
static FAILED: AtomicU32 = AtomicU32::new(0);
static SKIPPED: AtomicU32 = AtomicU32::new(0);

/// One check, which passes if `good` is true.
pub fn check(good: bool, name: &str) {
    let (count, word) = if good {
        (&PASSED, "pass")
    } else {
        (&FAILED, "FAIL")
    };
    count.fetch_add(1, Relaxed);
    crate::println!("{word} {name}");
}

/// A check that cannot run here. It does not fail the test.
pub fn skip(name: &str, why: &str) {
    SKIPPED.fetch_add(1, Relaxed);
    crate::println!("skip {name}: {why}");
}

/// Ends the test: switches the outputs off, prints the counts and waits. Call it from a thread, and
/// once. Another thread that goes on can set an output again.
pub fn done() -> ! {
    auris_start_esp32::outputs_off();
    crate::println!(
        "test done: {} passed, {} failed, {} skipped",
        PASSED.load(Relaxed),
        FAILED.load(Relaxed),
        SKIPPED.load(Relaxed)
    );
    crate::wait()
}
