//! Core 1 of the ESP32. It runs one function of the program, without the kernel and without a driver.
//!
//! ```ignore
//! static STACK: SecondCoreStack<4096> = SecondCoreStack::new();
//! static SUM: AtomicU32 = AtomicU32::new(0);
//!
//! fn work(_cx: SecondCoreCx) -> ! {
//!     loop { SUM.fetch_add(1, Relaxed); }
//! }
//!
//! // In a thread:
//! second_core::start(&cx, &STACK, work);
//! ```
//!
//! **Share data through atomics.** What does not compile on core 1:
//! - A call that asks for a [`ThreadCx`] or an `IsrCx`, so every call that waits, sends or opens a flash window.
//!   Core 1 has neither, and cannot get one from a thread.
//! - A static without a lock that is not [`Sync`], as everywhere in Rust.
//!
//! A few calls of the kernel and the drivers ask for no context, such as `Semaphore::try_acquire`, the wakers of
//! async tasks, or setting up a pin. The compiler cannot see on which core they run. On core 1 they end in a panic.
//!
//! Core 1 stands still while flash is written, up to about 24 ms for each erase. A panic or a fault on either core
//! stops both, and leaves one crash record. For one on core 1, its thread is `"core 1"`.
//!
//! Not there yet: nothing notices if core 1 hangs in a loop. It still stands still for flash writes then. Only a core 1
//! that masks all interrupts is noticed, at the next flash write. So keep it out of a product for now.
//!
//! While core 1 runs, a timer interrupts both cores every 20 ms, against fault 3.15 of the chip. It is timer 0 of
//! timer group 1, so nothing else can have that one. `proposals/second-core.md` says what the board has shown.

use core::{
    cell::UnsafeCell,
    marker::PhantomData,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
};

use auris_chip_esp32::{efuse, second_core as chip, timer};
use auris_crash::StackUse;
use auris_kernel::{Duration, Instant, ThreadCx};
use auris_runtime_esp32::second_core::{self as runtime, STACK_ALIGN};

/// What a crash record names as the thread.
pub(crate) const NAME: &str = "core 1";
/// What the stack holds where nothing was written yet.
const FILL: u8 = 0xA5;

/// The stack of core 1. Another type than that of a thread, so that a thread cannot get the same one.
#[repr(C, align(64))]
pub struct SecondCoreStack<const N: usize>(UnsafeCell<[u8; N]>);
// SAFETY: only core 1 uses the content, and `start` runs once.
unsafe impl<const N: usize> Sync for SecondCoreStack<N> {}

impl<const N: usize> SecondCoreStack<N> {
    /// `N` bytes, at least 2048 and a multiple of 64. Anything else does not compile.
    #[allow(clippy::new_without_default, reason = "a stack belongs in a static")]
    pub const fn new() -> Self {
        assert!(
            N >= 2048 && N.is_multiple_of(STACK_ALIGN),
            "the stack of core 1 is a multiple of 64, at least 2048"
        );
        Self(UnsafeCell::new([0; N]))
    }
}
const _: () = assert!(align_of::<SecondCoreStack<2048>>() == STACK_ALIGN);

/// Proof of running on core 1. It cannot leave that core, and no call of the kernel takes it.
pub struct SecondCoreCx(PhantomData<*mut ()>);

impl SecondCoreCx {
    /// The clock of the system. It is the same for both cores.
    pub fn now(&self) -> Instant {
        Instant::from_micros(timer::now())
    }
}

static WORK: AtomicUsize = AtomicUsize::new(0);
/// Address and size of the stack. Not called a stack, because `auris build` would count it as one.
static STACK_PLACE: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];

/// Starts core 1 with `work`, and returns once it runs. Other threads go on meanwhile. `work` is a function and
/// not a closure, so it can take nothing with it that belongs to a thread. It cannot be stopped, except by a crash
/// or a restart.
///
/// # Panics
/// If it was called before, if this chip has only one core, if core 1 does not run after 1 second, inside a flash
/// window, or if the program has connected `Source::SOFTWARE[1]`, which core 1 needs from here on.
pub fn start<const N: usize>(
    cx: &ThreadCx,
    stack: &'static SecondCoreStack<N>,
    work: fn(SecondCoreCx) -> !,
) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    assert!(
        !STARTED.swap(true, Relaxed),
        "core 1 has already started, and it has one function"
    );
    assert!(efuse::has_second_core(), "this chip has only one core");
    let bottom = stack.0.get().cast::<u8>();
    WORK.store(work as usize, Relaxed);
    STACK_PLACE[0].store(bottom as usize, Relaxed);
    STACK_PLACE[1].store(N, Relaxed);
    // SAFETY: only the first call gets here, in a thread. The type of the stack has the alignment, and nothing
    // else can use its content.
    unsafe {
        bottom.write_bytes(FILL, N);
        runtime::start(bottom, N, on_core_1);
    }
    let since = cx.now();
    while !chip::is_up() {
        assert!(
            (cx.now() - since).as_micros() <= chip::START_US,
            "core 1 did not start within 1 second"
        );
        cx.sleep(Duration::from_millis(1));
    }
}

fn on_core_1() -> ! {
    // SAFETY: `start` has stored a function of this type.
    let work = unsafe { core::mem::transmute::<usize, fn(SecondCoreCx) -> !>(WORK.load(Relaxed)) };
    work(SecondCoreCx(PhantomData))
}

/// The most that core 1 has ever used of its stack. Both are 0 before [`start`].
pub fn stack_use() -> StackUse {
    let [bottom, size] = [0, 1].map(|i| STACK_PLACE[i].load(Relaxed));
    let untouched = (0..size)
        // SAFETY: inside the stack. Racing with core 1 can only give a stale count.
        .take_while(|&i| unsafe { ((bottom + i) as *const u8).read_volatile() } == FILL)
        .count();
    StackUse::new(size - untouched, size)
}
