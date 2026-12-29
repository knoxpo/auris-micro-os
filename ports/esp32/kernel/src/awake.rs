//! The wake locks of the whole system. A driver whose work goes on without the processor holds one
//! meanwhile, because most clocks of the chip stop in sleep.

use core::cell::UnsafeCell;

use auris_chip_esp32::cpu;
pub use auris_sleep::locks::Owner;
use auris_sleep::locks::{Held, Locks};

struct Shared(UnsafeCell<Locks>);
// SAFETY: only `with` uses it, with every interrupt masked, and there is one core.
unsafe impl Sync for Shared {}
static LOCKS: Shared = Shared(UnsafeCell::new(Locks::new()));

/// Keep `work` short, because nothing can interrupt it.
pub fn with<R>(work: impl FnOnce(&mut Locks) -> R) -> R {
    // SAFETY: see above. `work` cannot reach this again, because `LOCKS` is private.
    cpu::masked(|| work(unsafe { &mut *LOCKS.0.get() }))
}

/// For a lock that nobody has to be warned of.
pub const NO_LIMIT: u32 = u32::MAX;

/// Milliseconds since the start. They wrap after 49 days.
pub fn now_ms() -> u32 {
    (crate::auris_port_now() / 1000) as u32
}

/// Keeps the device awake until it goes away.
#[derive(Debug)]
#[must_use = "it ends as soon as nobody has it any more"]
pub struct Awake(Option<Held>);

impl Awake {
    /// For the system itself, such as a driver. `limit` is in milliseconds.
    pub fn for_system(name: &'static str, limit: u32) -> Self {
        Self::new(Owner::System, name, limit)
    }

    pub fn new(owner: Owner, name: &'static str, limit: u32) -> Self {
        let now = now_ms();
        Self(Some(with(|locks| locks.hold(owner, name, now, limit))))
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        if let Some(held) = self.0.take() {
            with(|locks| locks.release(held));
        }
    }
}
