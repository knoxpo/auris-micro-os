//! Keeps crash records in RTC memory, which survives a reset but not a power cut.
//!
//! What only runs once is small and in flash, unlike the rest of this package.

use core::{
    fmt::{self, Write},
    panic::PanicInfo,
    ptr,
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
};

use auris_boot::{Flash, ImageRecord};
use auris_chip_esp32::{
    CRASH_AND_LOGS, LAYOUT,
    console::Console,
    flash::{FlashError, RomFlash, running_slot},
    pin,
    reset::{self, Reset},
    watchdog,
};
use auris_crash::{Area, Kind, RECORD_LEN, Record, StackUse, StoreError, Text};
use auris_kernel::{MAX_THREADS, port};
use auris_runtime_esp32::fault_address;

#[cfg(feature = "second-core")]
use {crate::second_core, auris_chip_esp32::cpu};

pub const AREA: Area = Area {
    start: CRASH_AND_LOGS.start,
    sectors: CRASH_AND_LOGS.size() / LAYOUT.sector_size,
    sector_size: LAYOUT.sector_size,
};

type Name = [u8; port::NAME_LEN];

/// What stays through a reset. One struct at the start of this memory, because after a failed
/// update the older version has to find what the newer one left.
#[repr(C)]
struct Kept {
    /// A record that is not in flash yet.
    pending: [u32; RECORD_LEN / 4],
    /// The number of the thread that runs now, or [`NONE`].
    running: u32,
    /// The names of all threads. A switch has no time to read them from flash.
    names: [Name; MAX_THREADS],
    /// The start of the hash of the program that runs. After a crash, another one may start.
    build: [u8; 8],
    /// The last time that a supervisor was alive, in microseconds, or 0. In two halves.
    alive: [u32; 2],
}
const NONE: u32 = u32::MAX;
#[unsafe(link_section = ".rtc_slow.auris")]
static mut KEPT: Kept = Kept {
    pending: [0; RECORD_LEN / 4],
    running: NONE,
    names: [[0; port::NAME_LEN]; MAX_THREADS],
    build: [0; 8],
    alive: [0; 2],
};

#[unsafe(no_mangle)]
fn auris_port_name(thread: usize, name: Name) {
    // SAFETY: the kernel calls this in a critical section, so nothing else is in here.
    unsafe { (&raw mut KEPT.names[thread]).write_volatile(name) };
}

/// Removes what the last program noted, so that a record of this one never has it. Not for a critical
/// section: loading this from flash takes longer than one may.
#[optimize(size)]
#[inline(never)]
#[unsafe(link_section = ".text.crash.forget_last")]
pub(crate) fn forget_last() {
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.load(Relaxed) {
        return;
    }
    DONE.store(true, Relaxed);
    // SAFETY: no thread runs yet, or never again.
    unsafe {
        (&raw mut KEPT.running).write_volatile(NONE);
        (&raw mut KEPT.build).write_volatile([0; 8]);
        (&raw mut KEPT.alive).write_volatile([0; 2]);
    }
}

pub(crate) fn note_thread() {
    let running = auris_kernel::current_index().map_or(NONE, |index| index as u32);
    // SAFETY: only the switch writes this, and it cannot interrupt itself.
    unsafe { (&raw mut KEPT.running).write_volatile(running) };
}

#[optimize(size)]
#[inline(never)]
#[unsafe(link_section = ".text.crash.running")]
fn running() -> Text<{ port::NAME_LEN }> {
    // SAFETY: any content is valid, also the noise after power came on.
    let running = unsafe { (&raw const KEPT.running).read_volatile() } as usize;
    if running >= MAX_THREADS {
        return Text::EMPTY;
    }
    // SAFETY: as above.
    Text::from_bytes(&unsafe { (&raw const KEPT.names[running]).read_volatile() })
}

/// Notes that the system is alive now, for the record of a hang. Only for one thread.
pub fn note_alive() {
    let now = crate::auris_port_now();
    // SAFETY: only one thread writes this, and nothing reads it before the next start.
    unsafe { (&raw mut KEPT.alive).write_volatile([now as u32, (now >> 32) as u32]) };
}

/// Not a bool, because the crash may have come from overwritten memory.
const YES: u32 = 0x1EF7_0C0D;
/// Whether the record of this crash is kept.
static LEFT: AtomicU32 = AtomicU32::new(0);

/// Masks all interrupts for good and switches the outputs off. If something in here fails too, the
/// watchdog resets.
#[optimize(size)]
#[inline(never)]
#[unsafe(link_section = ".text.crash.stop_all")]
fn stop_all() {
    // SAFETY: masks everything, for good.
    unsafe { core::arch::asm!("rsil {0}, 5", out(reg) _) };
    // The other core stands still from here on. If both fail, the first one leaves the record.
    #[cfg(feature = "second-core")]
    auris_chip_esp32::second_core::take_over();
    if LEFT.load(Relaxed) == YES {
        // Only the first crash says what went wrong. This one came while its record was completed.
        let _ = Console.write_str("\nanother crash, and the first record stays\n");
        Console::flush();
        watchdog::reset();
    }
    pin::outputs_off();
    watchdog::start(2);
    forget_last();
}

/// What a panic handler must do: switches the outputs off, prints the reason, leaves a record and resets.
#[optimize(size)]
#[unsafe(link_section = ".text.crash.on_panic")]
pub fn on_panic(info: &PanicInfo) -> ! {
    stop_all();
    let mut record = record(Kind::Panic, running());
    #[cfg(feature = "second-core")]
    if cpu::number() == 1 {
        record.thread = Text::new(second_core::NAME);
    }
    record.address = fault_address();
    if let Some(at) = info.location() {
        let file = at.file().rsplit('/').next().unwrap_or("");
        record.add(format_args!("{file}:{} ", at.line()));
    }
    record.add(format_args!("{}", info.message()));
    #[cfg(feature = "second-core")]
    if cpu::number() == 1 {
        let mut note = Text::<48>::EMPTY;
        let _ = write!(note, " (core 0 ran {:?})", running());
        // All of it or nothing. An address at the end of the message is worth more.
        if record.message.as_str().len() + note.as_str().len() <= record.message.bytes().len() {
            record.add(format_args!("{}", note.as_str()));
        }
    }
    leave(&mut record, "panic in thread")
}

/// Ends the program because of this thread: switches the outputs off, prints the reason, leaves a
/// record and resets.
#[optimize(size)]
#[unsafe(link_section = ".text.crash.give_up")]
pub fn give_up(kind: Kind, thread: &str, message: fmt::Arguments) -> ! {
    stop_all();
    let mut record = record(kind, Text::new(thread));
    record.add(message);
    leave(&mut record, "stopped because of")
}

#[optimize(size)]
#[inline(never)]
#[unsafe(link_section = ".text.crash.record")]
fn record(kind: Kind, thread: Text<{ port::NAME_LEN }>) -> Record {
    Record {
        // SAFETY: any content is valid, and only `collect` writes it, before the threads start.
        build: unsafe { (&raw const KEPT.build).read_volatile() },
        ..Record::new(kind, crate::auris_port_now(), thread, "")
    }
}

#[optimize(size)]
#[inline(never)]
#[unsafe(link_section = ".text.crash.keep")]
fn keep(record: &Record) {
    // SAFETY: only one thing runs, at the start or after a crash.
    unsafe {
        ptr::copy_nonoverlapping(
            record.to_bytes().as_ptr(),
            (&raw mut KEPT.pending).cast(),
            RECORD_LEN,
        )
    }
}

#[optimize(size)]
#[inline(never)]
#[unsafe(link_section = ".text.crash.leave")]
fn leave(record: &mut Record, what: &str) -> ! {
    keep(record);
    LEFT.store(YES, Relaxed);
    let _ = writeln!(
        Console,
        "\n{what} {:?}: {}",
        record.thread,
        record.message.as_str()
    );
    // Last, because the kernel's own data may be what is damaged. Then this ends in `stop_all`.
    let mut least_room = usize::MAX;
    for thread in (0..MAX_THREADS).filter_map(auris_kernel::info) {
        let name = Text::new(thread.name);
        let stack = StackUse::new(thread.stack_used, thread.stack_size);
        if name == record.thread {
            record.stack = stack;
        }
        let room = thread.stack_size - thread.stack_used;
        if room < least_room {
            least_room = room;
            record.fullest = (name, stack);
        }
    }
    #[cfg(feature = "second-core")]
    if cpu::number() == 1 {
        record.stack = second_core::stack_use();
    }
    keep(record);
    Console::flush();
    watchdog::reset()
}

/// Moves the record of the last crash, if there was one, to flash. Call it once at start.
/// After an error the record is still there for the next start, so do not panic on it:
/// that would replace it.
///
/// # Safety
/// The kernel has not started and no other code uses the flash or interrupts.
#[optimize(size)]
#[unsafe(link_section = ".text.crash.collect")]
pub unsafe fn collect(flash: &mut RomFlash) -> Result<Option<Record>, StoreError<FlashError>> {
    let mut bytes = [0; RECORD_LEN];
    // SAFETY: promised by the caller. The array is exactly this long.
    unsafe {
        ptr::copy_nonoverlapping(
            (&raw const KEPT.pending).cast(),
            bytes.as_mut_ptr(),
            RECORD_LEN,
        );
    }
    let hung = reset::reason() == Reset::RtcWatchdog;
    let record = Record::from_bytes(&bytes).or(hung.then(|| {
        // SAFETY: any content is valid.
        let [low, high] = unsafe { (&raw const KEPT.alive).read_volatile() };
        Record {
            uptime_us: u64::from(low) | u64::from(high) << 32,
            message: Text::new("no sign of life"),
            ..record(Kind::Watchdog, running())
        }
    }));
    // A hang is only a record from here on, and the notes about the last program can go.
    if let Some(record) = &record {
        keep(record);
    }
    forget_last();
    let build = own_build(flash);
    // SAFETY: as above.
    unsafe { (&raw mut KEPT.build).write_volatile(build) };
    let stored = record.map(|r| AREA.store(flash, r)).transpose();
    if stored.is_ok() {
        // SAFETY: as above. Only now, so that a reset before does not lose the record.
        unsafe { (&raw mut KEPT.pending).write_volatile([0; RECORD_LEN / 4]) };
    }
    stored
}

/// The first 8 bytes of the hash in the image record, which the bootloader has checked. Zeros if
/// flash cannot be read.
pub fn own_build(flash: &mut impl Flash) -> [u8; 8] {
    let mut build = [0; 8];
    if let Some(slot) = running_slot() {
        let at = LAYOUT.image_record(slot) + ImageRecord::SHA256_AT;
        let _ = flash.read(at, &mut build);
    }
    build
}

// Down here, because the messages of a panic hold line numbers.
/// For a restart that somebody asked for: masks all interrupts for good and switches the outputs off, as a
/// panic does, but leaves no record. The caller has to call `watchdog::reset` within 2 seconds, or the
/// watchdog does it. No thread runs any more, so the caller must not sleep or wait for one.
// Without this, a program that never calls it would still get its functions in another order.
#[inline(always)]
pub fn stop_for_restart() {
    stop_all();
}

// Only with the features `log` and `sleep`, because functions that nobody calls still change the order of the others.
/// The first 8 bytes of the hash of the program that runs, as `collect` has read them. Zeros if it could not.
/// Data that survives a restart is only good for the same program.
#[cfg(any(feature = "log", feature = "sleep"))]
#[inline(always)]
pub fn running_build() -> [u8; 8] {
    // SAFETY: any content is valid, and only `collect` writes it, before the threads start.
    unsafe { (&raw const KEPT.build).read_volatile() }
}

/// [`on_panic`] for a program that has something else to send before the report, such as its log. The record
/// is kept before that. So if `send` fails or hangs, there is still the right one.
#[cfg(feature = "log")]
#[inline(always)]
pub fn on_panic_after(info: &PanicInfo, send: impl FnOnce()) -> ! {
    stop_all();
    let mut record = panic_record(info);
    keep_first(&record);
    send();
    leave(&mut record, "panic in thread")
}

/// The same for [`give_up`].
#[cfg(feature = "log")]
#[inline(always)]
pub fn give_up_after(kind: Kind, thread: &str, message: fmt::Arguments, send: impl FnOnce()) -> ! {
    stop_all();
    let mut record = record(kind, Text::new(thread));
    record.add(message);
    keep_first(&record);
    send();
    leave(&mut record, "stopped because of")
}

/// From here on, another crash ends in `stop_all`, and this record stays.
#[cfg(feature = "log")]
#[inline(always)]
fn keep_first(record: &Record) {
    keep(record);
    LEFT.store(YES, Relaxed);
}

#[cfg(feature = "log")]
#[inline(always)]
fn panic_record(info: &PanicInfo) -> Record {
    let mut record = record(Kind::Panic, running());
    record.address = fault_address();
    if let Some(at) = info.location() {
        let file = at.file().rsplit('/').next().unwrap_or("");
        record.add(format_args!("{file}:{} ", at.line()));
    }
    record.add(format_args!("{}", info.message()));
    record
}
