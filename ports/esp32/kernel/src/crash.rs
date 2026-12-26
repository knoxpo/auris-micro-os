//! Keeps crash records in RTC memory, which survives a reset but not a power cut.

use core::{fmt::Write, panic::PanicInfo, ptr};

use auris_chip_esp32::{
    console::Console,
    flash::{FlashError, RomFlash},
    watchdog,
};
use auris_crash::{Area, Kind, RECORD_LEN, Record, StoreError, Text};
use esp_hal::{
    ram,
    rtc_cntl::{SocResetReason, reset_reason},
    system::Cpu,
};

/// The 64 KiB after slot B.
pub const AREA: Area = Area {
    start: 0x1F_0000,
    sectors: 16,
    sector_size: 0x1000,
};

/// The name of the thread that runs now.
#[ram(unstable(rtc_slow, persistent))]
static mut RUNNING: [u32; 4] = [0; 4];
/// A record that is not in flash yet.
#[ram(unstable(rtc_slow, persistent))]
static mut PENDING: [u32; RECORD_LEN / 4] = [0; RECORD_LEN / 4];

pub(crate) fn note_thread() {
    let name = auris_kernel::current_name().unwrap_or("");
    let mut words = [0; 4];
    for (word, bytes) in words.iter_mut().zip(name.as_bytes().chunks(4)) {
        let mut padded = [0; 4];
        padded[..bytes.len()].copy_from_slice(bytes);
        *word = u32::from_le_bytes(padded);
    }
    // SAFETY: only the switch writes this, and it cannot interrupt itself.
    unsafe { (&raw mut RUNNING).write_volatile(words) };
}

fn running() -> [u8; 16] {
    // SAFETY: any content is valid, and a torn read could only garble a name.
    let words = unsafe { (&raw const RUNNING).read_volatile() };
    let mut bytes = [0; 16];
    for (bytes, word) in bytes.chunks_mut(4).zip(words) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    bytes
}

/// What a panic handler must do: prints the reason, leaves a record and resets.
pub fn on_panic(info: &PanicInfo) -> ! {
    // SAFETY: masks everything, for good. A second panic in here ends in the watchdog.
    unsafe { core::arch::asm!("rsil {0}, 5", out(reg) _) };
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
            (&raw mut PENDING).cast(),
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
        ptr::copy_nonoverlapping((&raw const PENDING).cast(), bytes.as_mut_ptr(), RECORD_LEN);
    }
    let hung = matches!(
        reset_reason(Cpu::ProCpu),
        Some(SocResetReason::SysRtcWdt | SocResetReason::CoreRtcWdt | SocResetReason::Cpu0RtcWdt)
    );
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
        (&raw mut PENDING).write_volatile([0; RECORD_LEN / 4]);
        (&raw mut RUNNING).write_volatile([0; 4]);
    }
    Ok(stored)
}
