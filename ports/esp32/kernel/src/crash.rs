//! Keeps crash records in RTC memory, which survives a reset but not a power cut.

use core::{fmt::Write, panic::PanicInfo, ptr};

use auris_chip_esp32::{
    CRASH_AND_LOGS, LAYOUT,
    console::Console,
    flash::{FlashError, RomFlash},
    pin,
    reset::{self, Reset},
    watchdog,
};
use auris_crash::{Area, Kind, RECORD_LEN, Record, StoreError, Text};
use auris_kernel::{MAX_THREADS, port};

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
}
const NONE: u32 = u32::MAX;
#[unsafe(link_section = ".rtc_slow.auris")]
static mut KEPT: Kept = Kept {
    pending: [0; RECORD_LEN / 4],
    running: NONE,
    names: [[0; port::NAME_LEN]; MAX_THREADS],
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

/// What a panic handler must do: switches the outputs off, prints the reason, leaves a record and resets.
pub fn on_panic(info: &PanicInfo) -> ! {
    // SAFETY: masks everything, for good. A second panic in here ends in the watchdog.
    unsafe { core::arch::asm!("rsil {0}, 5", out(reg) _) };
    pin::outputs_off();
    watchdog::start(2);
    let mut message = Text::EMPTY;
    if let Some(at) = info.location() {
        let file = at.file().rsplit('/').next().unwrap_or("");
        let _ = write!(message, "{file}:{} ", at.line());
    }
    let _ = write!(message, "{}", info.message());
    let record = Record {
        kind: Kind::Panic,
        sequence: 0,
        uptime_us: crate::auris_port_now(),
        thread: Text::from_bytes(&running()),
        message,
    };
    // SAFETY: nothing else runs any more.
    unsafe {
        ptr::copy_nonoverlapping(
            record.to_bytes().as_ptr(),
            (&raw mut KEPT.pending).cast(),
            RECORD_LEN,
        )
    };
    let _ = writeln!(
        Console,
        "\npanic in thread {:?}: {}",
        record.thread,
        record.message.as_str()
    );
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
    let record = Record::from_bytes(&bytes).or(hung.then(|| Record {
        kind: Kind::Watchdog,
        sequence: 0,
        uptime_us: 0,
        thread: Text::from_bytes(&running()),
        message: Text::new("no sign of life"),
    }));
    let stored = record.map(|r| AREA.store(flash, r)).transpose()?;
    // SAFETY: as above. Only now, so that a power cut before does not lose the record.
    unsafe {
        (&raw mut KEPT.pending).write_volatile([0; RECORD_LEN / 4]);
        (&raw mut KEPT.running).write_volatile(NONE);
    }
    Ok(stored)
}
