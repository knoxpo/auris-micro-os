//! The 61 functions that the closed Bluetooth library calls, in the order that it expects.
//!
//! Each counts its calls, so that a test can show which ones the library really uses.
//!
//! Wi-Fi is not there and the controller never sleeps, so everything about sharing the radio or
//! sleeping has a fixed answer.

use core::{
    ffi::{c_char, c_void},
    mem::offset_of,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use auris_chip_esp32::{cpu, interrupt, random};

use crate::services;

/// Makes the table, the names and the counters out of one list, so that they cannot differ.
macro_rules! callbacks {
    ($(fn $name:ident($($argument:ident: $type:ty),*) $(-> $result:ty)? $body:block)*) => {
        #[allow(non_camel_case_types, reason = "the names of the library")]
        enum Number { $($name),* }
        const NAMES: &[&str] = &[$(stringify!($name)),*];
        static CALLS: [AtomicU32; NAMES.len()] = [const { AtomicU32::new(0) }; NAMES.len()];

        #[repr(C)]
        pub struct Table {
            version: u32,
            $(pub $name: unsafe extern "C" fn($($type),*) $(-> $result)?,)*
            magic: u32,
        }
        pub static TABLE: Table = Table {
            version: 0x0001_0005,
            $($name: {
                unsafe extern "C" fn $name($($argument: $type),*) $(-> $result)? {
                    CALLS[Number::$name as usize].fetch_add(1, Relaxed);
                    $body
                }
                $name
            },)*
            magic: 0xFADE_BEAD,
        };
    };
}

// The library checks both numbers, and finds the second one here.
const _: () = assert!(NAMES.len() == 61 && offset_of!(Table, magic) == 248);

/// The name of each callback, and how often the library has called it.
pub fn callbacks() -> impl Iterator<Item = (&'static str, u32)> {
    let calls = CALLS.iter().map(|calls| calls.load(Relaxed));
    NAMES.iter().copied().zip(calls)
}

type LibraryHandler = unsafe extern "C" fn(*const c_void);
type Entry = unsafe extern "C" fn(*mut c_void);
type Notify = unsafe extern "C" fn();

/// Microseconds in one cycle of the clock that the controller sleeps on, as a fraction with 19
/// binary places. `controller::start` makes that clock 500 kHz.
const SLEEP_CYCLE_US: u64 = 2 << 19;

// SAFETY, for every unsafe block in the list: the library passes only pointers and handles that
// fit the function, as its table of functions says. That cannot be checked here.
callbacks! {
    // Interrupts and critical sections.
    fn set_isr(line: i32, handler: LibraryHandler, argument: *const c_void) -> i32 {
        unsafe { services::set_handler(line as u32, handler, argument) };
        0
    }
    fn ints_on(lines: u32) {
        services::enable_interrupts(lines);
    }
    fn interrupt_disable() {
        services::enter_critical();
    }
    fn interrupt_restore() {
        services::exit_critical();
    }

    // Threads. The kernel switches at the end of a handler by itself.
    fn task_yield() {
        services::give_way();
    }
    fn task_yield_from_isr() {
        services::give_way();
    }

    // Semaphores and mutexes. `_woken` is for a scheduler that has to be told to switch.
    fn semphr_create(max: u32, count: u32) -> *mut c_void {
        services::semaphore_create(max, count)
    }
    fn semphr_delete(semaphore: *mut c_void) {
        services::free(semaphore.cast());
    }
    fn semphr_take_from_isr(semaphore: *mut c_void, _woken: *mut bool) -> i32 {
        unsafe { services::semaphore_take(semaphore, 0) }.into()
    }
    fn semphr_give_from_isr(semaphore: *mut c_void, _woken: *mut bool) -> i32 {
        unsafe { services::semaphore_give(semaphore) }.into()
    }
    fn semphr_take(semaphore: *mut c_void, milliseconds: u32) -> i32 {
        unsafe { services::semaphore_take(semaphore, milliseconds) }.into()
    }
    fn semphr_give(semaphore: *mut c_void) -> i32 {
        unsafe { services::semaphore_give(semaphore) }.into()
    }
    // Upstream has none of these four either.
    fn mutex_create() -> *mut c_void {
        not_supported("mutex_create")
    }
    fn mutex_delete(_mutex: *mut c_void) {
        not_supported("mutex_delete")
    }
    fn mutex_lock(_mutex: *mut c_void) -> i32 {
        not_supported("mutex_lock")
    }
    fn mutex_unlock(_mutex: *mut c_void) -> i32 {
        not_supported("mutex_unlock")
    }

    // Queues.
    fn queue_create(length: u32, item_size: u32) -> *mut c_void {
        services::queue_create(length, item_size)
    }
    fn queue_delete(queue: *mut c_void) {
        unsafe { services::queue_delete(queue) };
    }
    fn queue_send(queue: *mut c_void, item: *mut c_void, milliseconds: u32) -> i32 {
        unsafe { services::queue_send(queue, item, milliseconds) }.into()
    }
    fn queue_send_from_isr(queue: *mut c_void, item: *mut c_void, _woken: *mut c_void) -> i32 {
        unsafe { services::queue_send(queue, item, 0) }.into()
    }
    fn queue_recv(queue: *mut c_void, item: *mut c_void, milliseconds: u32) -> i32 {
        unsafe { services::queue_receive(queue, item, milliseconds) }.into()
    }
    fn queue_recv_from_isr(queue: *mut c_void, item: *mut c_void, _woken: *mut c_void) -> i32 {
        unsafe { services::queue_receive(queue, item, 0) }.into()
    }

    fn task_create(
        entry: Entry, name: *const c_char, stack_size: u32, argument: *mut c_void, priority: u32,
        handle: *mut *mut c_void, _core: u32
    ) -> i32 {
        unsafe { services::thread_create(entry, name, stack_size, argument, priority, handle) }
            .into()
    }
    fn task_delete(handle: *mut c_void) {
        // Only for the caller itself. The kernel cannot end another thread, so the controller
        // cannot be switched off once it runs.
        if !handle.is_null() {
            not_supported("task_delete for another thread");
        }
        services::end_thread()
    }
    // Also yes in a thread that has masked interrupts, as upstream answers.
    fn is_in_isr() -> i32 {
        (services::in_handler() || cpu::level() > 0).into()
    }
    fn cause_sw_intr_to_core(_core: i32, line: i32) -> i32 {
        assert!(line as u32 == interrupt::RADIO_SOFTWARE_LINE);
        interrupt::raise_radio_software_line();
        0
    }

    // Memory. The second one asks for memory inside the chip, and there is no other.
    fn malloc(bytes: u32) -> *mut c_void {
        allocate(bytes)
    }
    fn malloc_internal(bytes: u32) -> *mut c_void {
        allocate(bytes)
    }
    fn free(block: *mut c_void) {
        services::free(block.cast());
    }

    // `start` has already refused a chip whose address cannot be read.
    fn read_efuse_mac(address: *mut [u8; 6]) -> i32 {
        let Ok(factory) = auris_chip_esp32::efuse::address() else {
            return -1;
        };
        unsafe { address.write(factory.bluetooth().0) };
        0
    }
    fn srand(_seed: u32) {}
    // These are random once the analog part is on. The library also asks a little before that, as
    // it does upstream, so this one cannot refuse. Auris makes its keys with `random::fill`.
    fn rand() -> i32 {
        random::weak_word() as i32
    }

    // Sleep. The library only converts times, and may not sleep.
    fn btdm_lpcycles_2_hus(cycles: u32, _error: u32) -> u32 {
        ((u64::from(cycles) * SLEEP_CYCLE_US + (1 << 18)) >> 19) as u32
    }
    fn btdm_hus_2_lpcycles(us: u32) -> u32 {
        ((u64::from(us) << 19) / SLEEP_CYCLE_US) as u32
    }
    fn btdm_sleep_check_duration(_slots: *mut i32) -> i32 {
        0
    }
    fn btdm_sleep_enter_phase1(_cycles: i32) {}
    fn btdm_sleep_enter_phase2() {}
    fn btdm_sleep_exit_phase1() {}
    fn btdm_sleep_exit_phase2() {}
    fn btdm_sleep_exit_phase3() {}

    // Sharing the radio with Wi-Fi.
    fn coex_bt_wakeup_request() -> bool {
        false
    }
    fn coex_bt_wakeup_request_end() {}
    fn coex_bt_request(_event: u32, _latency: u32, _duration: u32) -> i32 {
        0
    }
    fn coex_bt_release(_event: u32) -> i32 {
        0
    }
    fn coex_register_bt_cb(_notify: Notify) -> i32 {
        0
    }
    fn coex_bb_reset_lock() -> u32 {
        0
    }
    fn coex_bb_reset_unlock(_state: u32) {}
    fn coex_schm_register_btdm_callback(_notify: Notify) -> i32 {
        0
    }
    fn coex_schm_status_bit_clear(_type: u32, _status: u32) {}
    fn coex_schm_status_bit_set(_type: u32, _status: u32) {}
    fn coex_schm_interval_get() -> u32 {
        0
    }
    fn coex_schm_curr_period_get() -> u8 {
        0
    }
    fn coex_schm_curr_phase_get() -> *mut c_void {
        core::ptr::null_mut()
    }
    fn coex_wifi_channel_get(_first: *mut u8, _second: *mut u8) -> i32 {
        -1
    }
    fn coex_register_wifi_channel_change_callback(_notify: Notify) -> i32 {
        0
    }

    // Handlers of a higher level, which the settings in `controller` switch off.
    fn set_isr_l3(line: i32, handler: LibraryHandler, argument: *const c_void) -> i32 {
        unsafe { services::set_handler(line as u32, handler, argument) };
        0
    }
    fn interrupt_l3_disable() {
        services::enter_critical();
    }
    fn interrupt_l3_restore() {
        services::exit_critical();
    }
    // Only with those handlers. Upstream has none either.
    fn custom_queue_create(_length: u32, _item_size: u32) -> *mut c_void {
        not_supported("custom_queue_create")
    }

    // What the sharing library that belongs to this version answers.
    fn coex_version_get(major: *mut u32, minor: *mut u32, patch: *mut u32) -> i32 {
        unsafe {
            major.write(2);
            minor.write(0);
            patch.write(0);
        }
        0
    }

    // Puts corrected functions in place of some in the ROM.
    fn patch_apply() {
        unsafe extern "C" {
            fn config_btdm_funcs_reset();
            fn config_ble_funcs_reset();
        }
        unsafe {
            config_btdm_funcs_reset();
            config_ble_funcs_reset();
        }
    }
}

fn allocate(bytes: u32) -> *mut c_void {
    services::allocate(bytes as usize).map_or(core::ptr::null_mut(), |block| block.as_ptr().cast())
}

fn not_supported(what: &str) -> ! {
    panic!("the radio library calls {what}, which Auris does not have")
}
