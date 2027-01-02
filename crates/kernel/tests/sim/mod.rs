//! A simulated chip. Each kernel thread is a thread of the host, but only the one the
//! kernel chose runs. Time is virtual: it moves only in `busy` and when all is idle, so
//! every run is the same.

use std::sync::{
    Condvar, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
    mpsc,
};

use auris_kernel::{IsrCx, MAX_THREADS, Priority, Thread, ThreadCx, ThreadId, port, spawn_raw};

struct Baton {
    mine: Mutex<bool>,
    changed: Condvar,
}

impl Baton {
    fn give(&self) {
        *self.mine.lock().unwrap() = true;
        self.changed.notify_one();
    }
    fn wait(&self) {
        let mut mine = self
            .changed
            .wait_while(self.mine.lock().unwrap(), |m| !*m)
            .unwrap();
        *mine = false;
    }
}

thread_local!(static ME: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });
static NOW: AtomicU64 = AtomicU64::new(0);
static ALARM: AtomicU64 = AtomicU64::new(u64::MAX);
static MASKED: AtomicBool = AtomicBool::new(false);
static WINDOW: AtomicBool = AtomicBool::new(false);
/// Whether the running thread has masked interrupts itself.
static MASKED_BY_THREAD: AtomicBool = AtomicBool::new(false);
static DONE: Mutex<Option<mpsc::Sender<Result<(), String>>>> = Mutex::new(None);

fn baton(handle: usize) -> &'static Baton {
    // SAFETY: handles are leaked `Baton`s.
    unsafe { &*(handle as *const Baton) }
}

#[unsafe(no_mangle)]
fn auris_port_first_frame(_top: *mut u8, entry: extern "C" fn(usize) -> !, arg: usize) -> usize {
    let b: &'static Baton = Box::leak(Box::new(Baton {
        mine: Mutex::new(false),
        changed: Condvar::new(),
    }));
    let handle = std::ptr::from_ref(b) as usize;
    std::thread::spawn(move || {
        ME.set(handle);
        b.wait();
        entry(arg)
    });
    handle
}

/// The names that the kernel handed over, by number.
pub static NAMES: Mutex<[[u8; port::NAME_LEN]; MAX_THREADS]> =
    Mutex::new([[0; port::NAME_LEN]; MAX_THREADS]);

#[unsafe(no_mangle)]
fn auris_port_name(thread: usize, name: [u8; port::NAME_LEN]) {
    NAMES.lock().unwrap()[thread] = name;
}

#[unsafe(no_mangle)]
fn auris_port_start() -> ! {
    baton(port::on_switch(0)).give();
    loop {
        std::thread::park();
    }
}

#[unsafe(no_mangle)]
fn auris_port_reschedule() -> bool {
    assert!(!MASKED.load(SeqCst), "a switch inside a critical section");
    if MASKED_BY_THREAD.load(SeqCst) {
        return false;
    }
    let me = ME.get();
    let next = port::on_switch(me);
    if next != me {
        baton(next).give();
        baton(me).wait();
    }
    true
}

#[unsafe(no_mangle)]
fn auris_port_enter() -> usize {
    assert!(!MASKED.swap(true, SeqCst), "the kernel locked itself twice");
    0
}

#[unsafe(no_mangle)]
fn auris_port_exit(_state: usize) {
    MASKED.store(false, SeqCst);
}

#[unsafe(no_mangle)]
fn auris_port_enter_window() -> usize {
    assert!(
        !MASKED.load(SeqCst),
        "a flash window inside a critical section"
    );
    usize::from(WINDOW.swap(true, SeqCst))
}

#[unsafe(no_mangle)]
fn auris_port_exit_window(state: usize) {
    WINDOW.store(state != 0, SeqCst);
}

/// Lets time pass without interrupts, as flash hardware does.
pub fn flash_operation(us: u64) {
    assert!(WINDOW.load(SeqCst), "outside a flash window");
    NOW.fetch_add(us, SeqCst);
}

/// Sets the clock before [`boot`].
pub fn start_clock_at(us: u64) {
    NOW.store(us, SeqCst);
}

#[unsafe(no_mangle)]
fn auris_port_cycles() -> u32 {
    NOW.load(SeqCst) as u32
}

#[unsafe(no_mangle)]
fn auris_port_now() -> u64 {
    NOW.load(SeqCst)
}

#[unsafe(no_mangle)]
fn auris_port_alarm(at: u64) {
    ALARM.store(at, SeqCst);
}

#[unsafe(no_mangle)]
fn auris_port_highest_bit(bits: u32) -> u32 {
    bits.ilog2()
}

#[unsafe(no_mangle)]
fn auris_port_idle() {
    let alarm = ALARM.load(SeqCst);
    if alarm == u64::MAX {
        finish(Err("every thread waits forever".into()));
        std::thread::park();
    }
    NOW.fetch_max(alarm, SeqCst);
    fire_alarm();
}

fn fire_alarm() {
    ALARM.store(u64::MAX, SeqCst);
    if port::on_alarm() {
        auris_port_reschedule();
    }
}

/// Uses the processor for this long. Others may preempt.
pub fn busy(us: u64) {
    let mut left = us;
    while left > 0 {
        let step = left.min(ALARM.load(SeqCst).saturating_sub(NOW.load(SeqCst)));
        NOW.fetch_add(step, SeqCst);
        left -= step;
        if ALARM.load(SeqCst) <= NOW.load(SeqCst) {
            fire_alarm();
        }
    }
}

/// Masks interrupts as a thread does it, not the kernel. Returns what [`unmask`] needs.
pub fn mask() -> bool {
    MASKED_BY_THREAD.swap(true, SeqCst)
}

/// Ends [`mask`], and makes the switch that waited for it.
pub fn unmask(before: bool) {
    MASKED_BY_THREAD.store(before, SeqCst);
    if !before && port::switch_due() {
        auris_port_reschedule();
    }
}

/// Runs `f` with interrupts masked by the thread itself.
pub fn masked(f: impl FnOnce()) {
    let before = mask();
    f();
    unmask(before);
}

/// Runs `handler` as an interrupt would, on top of the current thread.
pub fn interrupt(handler: impl FnOnce(&IsrCx)) {
    let before = mask();
    // SAFETY: this is the port, and `unmask` asks for a switch.
    handler(&unsafe { IsrCx::new() });
    unmask(before);
}

/// Starts a thread that ends when `f` returns.
pub fn spawn(
    name: &'static str,
    priority: u8,
    f: impl FnOnce(&ThreadCx) + Send + 'static,
) -> ThreadId {
    type Job = Box<dyn FnOnce(&ThreadCx) + Send>;
    extern "C" fn entry(job: usize) -> ! {
        // SAFETY: made by `Box::into_raw` below, and used once.
        let job = unsafe { Box::from_raw(job as *mut Job) };
        // SAFETY: the entry function of a thread.
        let cx = unsafe { ThreadCx::new() };
        let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            job(&cx);
            cx.exit()
        }));
        let text = e.downcast_ref::<String>().cloned();
        let text = text.or(e.downcast_ref::<&str>().map(|s| s.to_string()));
        finish(Err(text.unwrap_or_default()));
        loop {
            std::thread::park();
        }
    }
    let job: Job = Box::new(f);
    let arg = Box::into_raw(Box::new(job)) as usize;
    let stack = Box::leak(Box::new([0u128; 64]));
    // SAFETY: the stack is leaked, and `entry` matches `arg`.
    unsafe {
        spawn_raw(
            name,
            Priority::new(priority),
            stack.as_mut_ptr().cast(),
            1024,
            entry,
            arg,
        )
    }
    .expect("room for a thread")
}

fn finish(result: Result<(), String>) {
    if let Some(done) = DONE.lock().unwrap().take() {
        done.send(result).unwrap();
    }
}

/// Boots the kernel, runs `test` in a thread of priority 1 and returns when it is over.
/// There is one kernel per process, so each test file calls this once.
pub fn boot(test: impl FnOnce(&ThreadCx) + Send + 'static) {
    boot_with(&[], test);
}

/// The same, for a test that may need more seconds than others.
pub fn boot_for(seconds: u64, test: impl FnOnce(&ThreadCx) + Send + 'static) {
    run(seconds, &[], test);
}

/// The same as [`boot`], with these threads beside it.
pub fn boot_with(
    threads: &'static [&'static Thread],
    test: impl FnOnce(&ThreadCx) + Send + 'static,
) {
    // Long, because a busy computer can need 20 seconds for a test that does not hang.
    run(120, threads, test);
}

fn run(
    seconds: u64,
    threads: &'static [&'static Thread],
    test: impl FnOnce(&ThreadCx) + Send + 'static,
) {
    let (send, done) = mpsc::channel();
    *DONE.lock().unwrap() = Some(send);
    std::thread::spawn(move || {
        spawn("test", 1, |cx| {
            test(cx);
            finish(Ok(()));
        });
        auris_kernel::start(threads)
    });
    if let Err(e) = done
        .recv_timeout(std::time::Duration::from_secs(seconds))
        .expect("the test hangs")
    {
        panic!("{e}");
    }
}
