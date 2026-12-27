//! Calls the callbacks of the radio driver as the closed library would, and checks what each does.
//! The radio stays off, so this also runs in the emulator.
//!
//! Left out are the 5 that Auris does not have, which panic, and `patch_apply`, which only works
//! inside the library. `radio-start` checks that one.
#![no_std]
#![no_main]

use core::{
    ffi::c_void,
    ptr::null_mut,
    sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::Relaxed},
};

use auris::{Duration, Instant, Priority, Stack, Thread, ThreadCx, println};
use auris_chip_esp32::efuse;
use auris_radio_esp32::{
    callback_test::{TABLE, give_memory},
    callbacks, heap_use,
};

static STACK: Stack<8192> = Stack::new();
static MAIN: Thread = Thread::new("main", Priority::new(PRIORITY), &STACK, main);
auris::app!(MAIN);
const PRIORITY: u8 = 5;

const LEFT_OUT: [&str; 6] = [
    "mutex_create",
    "mutex_delete",
    "mutex_lock",
    "mutex_unlock",
    "custom_queue_create",
    "patch_apply",
];

/// Calls one callback.
macro_rules! call {
    ($name:ident($($argument:expr),*)) => {
        // SAFETY: every call here follows the rules of the library: only live handles, pointers to
        // memory of the right size, and handlers and threads that fit.
        unsafe { (TABLE.$name)($($argument),*) }
    };
}

fn main(cx: ThreadCx) -> ! {
    give_memory();
    memory();
    semaphores(&cx);
    queues(&cx);
    critical_sections();
    handlers();
    // After `handlers`, because the thread needs an interrupt.
    threads(&cx);
    numbers();
    fixed_answers();

    let mut tested = 0;
    for (name, calls) in callbacks() {
        assert_eq!(calls == 0, LEFT_OUT.contains(&name), "{name}: {calls}");
        tested += u32::from(calls > 0);
    }
    println!("{tested} callbacks were tested, and these left out: {LEFT_OUT:?}");
    println!("callback-test: ok");
    loop {
        cx.sleep(Duration::from_millis(1000));
    }
}

fn used() -> usize {
    heap_use().used
}

fn memory() {
    let before = used();
    let a = call!(malloc(100)).cast::<u8>();
    let b = call!(malloc_internal(100)).cast::<u8>();
    assert!(!a.is_null() && !b.is_null() && a.addr().abs_diff(b.addr()) >= 100);
    assert!(a.addr() % 8 == 0 && b.addr() % 8 == 0);
    // SAFETY: both blocks have 100 bytes.
    unsafe {
        a.write_bytes(1, 100);
        b.write_bytes(2, 100);
        assert_eq!((a.add(99).read(), b.read()), (1, 2));
    }
    call!(free(a.cast()));
    call!(free(b.cast()));
    call!(free(null_mut()));
    assert_eq!(used(), before);
    assert!(call!(malloc(1 << 20)).is_null());
    println!("memory: ok");
}

/// Runs `work` and checks how many milliseconds it took.
fn takes(cx: &ThreadCx, ms: u64, work: impl FnOnce()) {
    let start: Instant = cx.now();
    work();
    let took = (cx.now() - start).as_micros();
    // One more is fine, for what else the chip does.
    assert!((ms * 1000..(ms + 1) * 1000).contains(&took), "{took} us");
}

fn semaphores(cx: &ThreadCx) {
    let before = used();
    let s = call!(semphr_create(2, 1));
    assert!(!s.is_null());
    assert_eq!(call!(semphr_take(s, 0)), 1);
    takes(cx, 0, || assert_eq!(call!(semphr_take(s, 0)), 0));
    takes(cx, 20, || assert_eq!(call!(semphr_take(s, 20)), 0));
    assert_eq!(call!(semphr_give(s)), 1);
    assert_eq!(call!(semphr_give(s)), 1);
    assert_eq!(call!(semphr_give(s)), 0, "more than the most");
    assert_eq!(call!(semphr_take(s, u32::MAX)), 1);
    call!(semphr_delete(s));
    assert_eq!(used(), before);
    println!("semaphores: ok");
}

fn queues(cx: &ThreadCx) {
    let before = used();
    let q = call!(queue_create(2, 5));
    assert!(!q.is_null());
    let send = |text: &[u8; 5], ms| {
        let mut item = *text;
        call!(queue_send(q, (&raw mut item).cast(), ms))
    };
    let receive = |ms| {
        let mut item = [0; 5];
        (call!(queue_recv(q, (&raw mut item).cast(), ms)) == 1).then_some(item)
    };
    takes(cx, 20, || assert_eq!(receive(20), None));
    // More rounds than places, so it has to start over.
    for _ in 0..3 {
        assert_eq!(send(b"first", 0), 1);
        assert_eq!(send(b"after", u32::MAX), 1);
        takes(cx, 20, || assert_eq!(send(b"third", 20), 0));
        assert_eq!(receive(0), Some(*b"first"));
        assert_eq!(receive(u32::MAX), Some(*b"after"));
    }
    call!(queue_delete(q));
    assert_eq!(used(), before);
    assert!(call!(queue_create(u32::MAX, 5)).is_null());
    assert_eq!(used(), before);
    println!("queues: ok");
}

// Interrupts. The line that only software raises stands for the radio.

const LINE: i32 = 7;
static HANDLED: AtomicU32 = AtomicU32::new(0);
static ARGUMENT: AtomicU32 = AtomicU32::new(0);

extern "C" fn count(argument: *const c_void) {
    HANDLED.fetch_add(1, Relaxed);
    ARGUMENT.store(argument.addr() as u32, Relaxed);
}

fn handled() -> u32 {
    HANDLED.swap(0, Relaxed)
}

fn raise() {
    assert_eq!(call!(cause_sw_intr_to_core(0, LINE)), 0);
}

fn critical_sections() {
    assert_eq!(call!(set_isr(LINE, count, 1234 as *const c_void)), 0);
    call!(ints_on(1 << LINE));
    raise();
    assert_eq!((handled(), ARGUMENT.load(Relaxed)), (1, 1234));

    assert_eq!(call!(is_in_isr()), 0);
    for (enter, leave) in [
        (TABLE.interrupt_disable, TABLE.interrupt_restore),
        (TABLE.interrupt_l3_disable, TABLE.interrupt_l3_restore),
    ] {
        // SAFETY: as in `call`. They come in pairs.
        unsafe {
            enter();
            enter();
            raise();
            leave();
            assert_eq!(handled(), 0, "the first `leave` ended the section");
            assert_eq!((TABLE.is_in_isr)(), 1);
            leave();
        }
        assert_eq!((handled(), call!(is_in_isr())), (1, 0));
    }
    println!("critical sections: ok");
}

static SEMAPHORE: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static QUEUE: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

/// Everything that the library may do in a handler. Runs with an empty semaphore and an empty
/// queue, and leaves both as they were.
extern "C" fn in_handler(_: *const c_void) {
    assert_eq!(call!(is_in_isr()), 1);
    let mut woken = false;
    let s = SEMAPHORE.load(Relaxed);
    assert_eq!(call!(semphr_take_from_isr(s, &raw mut woken)), 0);
    assert_eq!(call!(semphr_give_from_isr(s, &raw mut woken)), 1);
    assert_eq!(call!(semphr_give_from_isr(s, &raw mut woken)), 0);
    assert_eq!(call!(semphr_take_from_isr(s, &raw mut woken)), 1);
    let q = QUEUE.load(Relaxed);
    let mut item = 77_u32;
    let at = (&raw mut item).cast();
    assert_eq!(call!(queue_recv_from_isr(q, at, null_mut())), 0);
    assert_eq!(call!(queue_send_from_isr(q, at, null_mut())), 1);
    assert_eq!(call!(queue_send_from_isr(q, at, null_mut())), 0);
    item = 0;
    assert_eq!(call!(queue_recv_from_isr(q, at, null_mut())), 1);
    assert_eq!(item, 77);
    call!(task_yield_from_isr());
    HANDLED.fetch_add(1, Relaxed);
}

/// Sends one number to the thread that waits for it.
extern "C" fn send(argument: *const c_void) {
    let mut item = argument.addr() as u32;
    let at = (&raw mut item).cast();
    let sent = call!(queue_send_from_isr(QUEUE.load(Relaxed), at, null_mut()));
    HANDLED.fetch_add(sent as u32, Relaxed);
}

fn handlers() {
    SEMAPHORE.store(call!(semphr_create(1, 0)), Relaxed);
    QUEUE.store(call!(queue_create(1, 4)), Relaxed);
    assert_eq!(call!(set_isr_l3(LINE, in_handler, null_mut())), 0);
    raise();
    assert_eq!(handled(), 1);
    println!("handlers: ok");
}

// The thread.

static STEP: AtomicU32 = AtomicU32::new(0);
static RIGHT: AtomicBool = AtomicBool::new(false);

extern "C" fn thread(argument: *mut c_void) {
    RIGHT.store(argument.addr() == 4321, Relaxed);
    STEP.store(1, Relaxed);
    let mut item = 0_u32;
    let at = (&raw mut item).cast();
    let got = call!(queue_recv(QUEUE.load(Relaxed), at, u32::MAX));
    STEP.store(if got == 1 { item } else { 0 }, Relaxed);
    call!(task_delete(null_mut()));
}

fn threads(cx: &ThreadCx) {
    let mut handle = null_mut();
    let made = call!(task_create(
        thread,
        c"library".as_ptr(),
        4096,
        4321 as *mut c_void,
        PRIORITY.into(),
        &raw mut handle,
        0
    ));
    assert!(made == 1 && !handle.is_null());
    // As urgent as this one, so it waits for its turn.
    assert_eq!(STEP.load(Relaxed), 0);
    call!(task_yield());
    assert!(STEP.load(Relaxed) == 1 && RIGHT.load(Relaxed));

    call!(set_isr(LINE, send, 55 as *const c_void));
    raise();
    cx.sleep(Duration::from_millis(1));
    assert_eq!((handled(), STEP.load(Relaxed)), (1, 55));
    let left = (0..auris::MAX_THREADS)
        .filter_map(auris::info)
        .any(|thread| thread.name == "library");
    assert!(!left, "`task_delete` did not end the thread");
    println!("threads: ok");
}

fn numbers() {
    let mut address = [0; 6];
    let result = call!(read_efuse_mac(&raw mut address));
    // Does not print the address, which tells this board from all others.
    match efuse::address() {
        Ok(factory) => {
            assert_eq!(result, 0);
            assert!(address == factory.bluetooth().0, "another address");
            println!("the address is the factory's");
        }
        Err(error) => {
            assert_eq!(result, -1);
            println!("the factory address cannot be read, and the callback says so: {error:?}");
        }
    }

    call!(srand(1));
    let first = call!(rand());
    assert!((0..8).any(|_| call!(rand()) != first), "always {first}");

    // The clock for sleep has 500 kHz.
    assert_eq!(call!(btdm_hus_2_lpcycles(1000)), 500);
    assert_eq!(call!(btdm_lpcycles_2_hus(500, 0)), 1000);
    assert_eq!(call!(btdm_hus_2_lpcycles(u32::MAX)), u32::MAX / 2);
    println!("numbers: ok");
}

extern "C" fn never() {
    panic!("nobody shares the radio");
}

/// The controller may not sleep, and there is no Wi-Fi.
fn fixed_answers() {
    assert_eq!(call!(btdm_sleep_check_duration(null_mut())), 0);
    call!(btdm_sleep_enter_phase1(0));
    call!(btdm_sleep_enter_phase2());
    call!(btdm_sleep_exit_phase1());
    call!(btdm_sleep_exit_phase2());
    call!(btdm_sleep_exit_phase3());

    assert!(!call!(coex_bt_wakeup_request()));
    call!(coex_bt_wakeup_request_end());
    assert_eq!(call!(coex_bt_request(1, 2, 3)), 0);
    assert_eq!(call!(coex_bt_release(1)), 0);
    assert_eq!(call!(coex_register_bt_cb(never)), 0);
    let state = call!(coex_bb_reset_lock());
    call!(coex_bb_reset_unlock(state));
    assert_eq!(call!(coex_schm_register_btdm_callback(never)), 0);
    call!(coex_schm_status_bit_clear(1, 1));
    call!(coex_schm_status_bit_set(1, 1));
    assert_eq!(call!(coex_schm_interval_get()), 0);
    assert_eq!(call!(coex_schm_curr_period_get()), 0);
    assert!(call!(coex_schm_curr_phase_get()).is_null());
    let (mut first, mut second) = (0, 0);
    assert_eq!(
        call!(coex_wifi_channel_get(&raw mut first, &raw mut second)),
        -1
    );
    assert_eq!(call!(coex_register_wifi_channel_change_callback(never)), 0);
    let mut version = [9; 3];
    let [major, minor, patch] = &mut version;
    assert_eq!(call!(coex_version_get(major, minor, patch)), 0);
    assert_eq!(version, [2, 0, 0]);
    println!("fixed answers: ok");
}
