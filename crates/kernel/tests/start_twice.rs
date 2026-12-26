//! The kernel cannot be started again from one of its threads.

#[allow(dead_code, reason = "shared with the other tests")]
mod sim;

use auris_kernel::*;

#[test]
#[should_panic(expected = "the kernel has already started")]
fn start_twice() {
    sim::boot(|cx| {
        let _ = cx;
        start(&[]);
    });
}
