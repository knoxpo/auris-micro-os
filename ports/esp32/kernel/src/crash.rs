//! Keeps crash records in RTC memory, which survives a reset but not a power cut.

use core::{
    fmt::{self, Write},
    panic::PanicInfo,
    ptr,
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

pub(crate) fn note_thread() {
    let running = auris_kernel::current_index().map_or(NONE, |index| index as u32);
    // SAFETY: only the switch writes this, and it cannot interrupt itself.
    unsafe { (&raw mut KEPT.running).write_volatile(running) };
}

fn running() -> Name {
    // SAFETY: any content is valid, also the noise after power came on.
    unsafe {
        let running = (&raw const KEPT.running).read_volatile() as usize;
        if running < MAX_THREADS {
            (&raw const KEPT.names[running]).read_volatile()
        } else {
            [0; port::NAME_LEN]
        }
    }
}

/// Notes that the system is alive now, for the record of a hang. Only for one thread.
pub fn note_alive() {
    let now = crate::auris_port_now();
    // SAFETY: only one thread writes this, and nothing reads it before the next start.
    unsafe { (&raw mut KEPT.alive).write_volatile([now as u32, (now >> 32) as u32]) };
}

/// Masks all interrupts for good and switches the outputs off. If something in here fails too, the
/// watchdog resets.
fn stop_all() {
    // SAFETY: masks everything, for good.
    unsafe { core::arch::asm!("rsil {0}, 5", out(reg) _) };
    pin::outputs_off();
    watchdog::start(2);
}

/// What a panic handler must do: switches the outputs off, prints the reason, leaves a record and resets.
pub fn on_panic(info: &PanicInfo) -> ! {
    stop_all();
    let mut message = Text::EMPTY;
    if let Some(at) = info.location() {
        let file = at.file().rsplit('/').next().unwrap_or("");
        let _ = write!(message, "{file}:{} ", at.line());
    }
    let _ = write!(message, "{}", info.message());
    let record = Record {
        message,
        address: fault_address(),
        ..record(Kind::Panic, Text::from_bytes(&running()))
    };
    leave(record, "panic in thread")
}

/// Ends the program because of this thread: switches the outputs off, prints the reason, leaves a
/// record and resets.
pub fn give_up(kind: Kind, thread: &str, message: fmt::Arguments) -> ! {
    stop_all();
    let mut record = record(kind, Text::new(thread));
    let _ = record.message.write_fmt(message);
    leave(record, "stopped because of")
}

fn record(kind: Kind, thread: Text<{ port::NAME_LEN }>) -> Record {
    Record {
        // SAFETY: any content is valid, and only `collect` writes it, before the threads start.
        build: unsafe { (&raw const KEPT.build).read_volatile() },
        ..Record::new(kind, crate::auris_port_now(), thread, "")
    }
}

fn leave(mut record: Record, what: &str) -> ! {
    let keep = |record: &Record| {
        // SAFETY: nothing else runs any more.
        unsafe {
            ptr::copy_nonoverlapping(
                record.to_bytes().as_ptr(),
                (&raw mut KEPT.pending).cast(),
                RECORD_LEN,
            )
        }
    };
    keep(&record);
    let _ = writeln!(
        Console,
        "\n{what} {:?}: {}",
        record.thread,
        record.message.as_str()
    );
    // Last, because the kernel's own data may be what is damaged. The record is there by now.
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
    keep(&record);
    Console::flush();
    watchdog::reset()
}

/// Moves the record of the last crash, if there was one, to flash. Call it once at start.
/// After an error the record is still there for the next start, so do not panic on it:
/// that would replace it.
///
/// # Safety
/// The kernel has not started and no other code uses the flash or interrupts.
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
            ..record(Kind::Watchdog, Text::from_bytes(&running()))
        }
    }));
    let stored = record.map(|r| AREA.store(flash, r)).transpose();
    let build = own_build(flash);
    // SAFETY: as above. Only now, so that a power cut before does not lose the record.
    unsafe {
        if stored.is_ok() {
            (&raw mut KEPT.pending).write_volatile([0; RECORD_LEN / 4]);
        }
        (&raw mut KEPT.running).write_volatile(NONE);
        (&raw mut KEPT.build).write_volatile(build);
        (&raw mut KEPT.alive).write_volatile([0; 2]);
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
