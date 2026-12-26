//! A thread that ends while it holds a mutex is a mistake that must not go unnoticed.

#[allow(dead_code, reason = "shared with the other tests")]
mod sim;

use auris_kernel::*;

#[test]
#[should_panic(expected = "a thread that holds a mutex cannot end")]
fn exit_with_mutex() {
    sim::boot(|cx| {
        static M: Mutex<u32> = Mutex::new(0);
        sim::spawn("leaks", 5, |cx| {
            core::mem::forget(M.lock(cx, Deadline::NEVER).unwrap());
        });
        cx.sleep(Duration::from_millis(1));
    });
}
