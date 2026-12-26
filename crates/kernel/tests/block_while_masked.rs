//! Blocking with interrupts masked could never end.

#[allow(dead_code, reason = "shared with the other tests")]
mod sim;

use auris_kernel::*;

#[test]
#[should_panic(expected = "a thread cannot block while interrupts are masked")]
fn block_while_masked() {
    sim::boot(|cx| {
        sim::masked(|| cx.sleep(Duration::from_millis(1)));
    });
}
