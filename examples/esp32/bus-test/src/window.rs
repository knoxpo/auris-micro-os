//! An async transfer that ends while flash is written. Its waker is in flash, so the interrupt has to
//! wait until flash can be read again.

use core::{future::Future, pin::pin, sync::atomic::Ordering::Relaxed, task::Context};

use auris_boot::Flash;
use auris_chip_esp32::{
    SETTINGS,
    flash::RomFlash,
    i2c::{Error, Spin},
    timer,
};
use auris_kernel::{ThreadCx, flash_window};
use auris_kernel_esp32::flash::WindowedFlash;
use auris_runtime_esp32::println;
use embedded_hal_async::i2c::I2c;

use crate::{
    check,
    pretend::{WOKEN, bus, finish, waker},
    wait_us,
};

/// The first sector of the settings. No other test needs it.
const SPARE: u32 = SETTINGS.start;

/// Starts a transfer to nobody, whose address ends after about 1 ms, and runs `during` meanwhile.
/// Returns its result, and whether the waker was called afterwards and the transfer then ended as
/// it should. That takes one more step, because the controller most likely reports a missing answer late.
fn transfer_during<R>(during: impl FnOnce() -> R) -> (R, bool) {
    let mut i2c = bus(Spin);
    let mut future = pin!(i2c.write(0x43, &[]));
    let waker = waker();
    let mut context = Context::from_waker(&waker);
    WOKEN.store(false, Relaxed);
    let started = future.as_mut().poll(&mut context).is_pending();
    let result = during();
    let woken = WOKEN.load(Relaxed);
    let end = finish(future);
    let right = started && woken && end == Some(Err(Error::NoDevice));
    if !right {
        println!("started: {started}, woken: {woken}, end: {end:?}");
    }
    (result, right)
}

pub fn run(cx: &ThreadCx) {
    // First without a flash command, so that a waker that comes too early does no harm.
    let (early, right) = transfer_during(|| {
        flash_window(cx, || {
            wait_us(5_000);
            WOKEN.load(Relaxed)
        })
    });
    check(!early && right, "in a flash window, no waker is called");
    if early {
        // With a real flash command, the chip would crash now.
        return;
    }

    // SAFETY: nothing else uses flash commands, and the windows keep handlers in flash waiting.
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    let mut all_right = true;
    let mut shortest = u64::MAX;
    for _ in 0..5 {
        let from = timer::now();
        let (erased, right) = transfer_during(|| flash.erase_sector(SPARE));
        shortest = shortest.min(timer::now() - from);
        all_right &= erased.is_ok() && right;
    }
    println!("the shortest erase with a transfer took {shortest} us");
    check(
        all_right && shortest > 2_000,
        "async transfer that ends while flash is erased",
    );
}
