//! Flash access through the functions in the chip's ROM.
//!
//! Code that runs from flash cannot be fetched while a flash command runs. So each
//! operation turns the cache off, and the code that does this sits in RAM (`.rwtext`).

use auris_boot::{Flash, RangeError, Region, Slot};

use crate::{LAYOUT, image::PAGE, layout, reg};

const CACHE_CONTROL: usize = 0x3FF0_0040;
const CACHE_MASK: usize = 0x3FF0_0044;
const CACHE_STATE: usize = 0x3FF0_03F0;
const CACHE_ENABLE: u32 = 1 << 3;
/// The flash page behind each 64 KiB of address space, for core 0.
const PAGE_TABLE: usize = 0x3FF1_0000;

/// The controller that the ROM uses for commands to the flash chip: where a command starts, and the
/// first word of the answer.
const COMMAND: usize = 0x3FF4_2000;
const ANSWER: usize = 0x3FF4_2080;
const COMMAND_READ_ID: u32 = 1 << 28;

// Entry points in the ESP32 ROM. They are fixed in silicon.
const ROM_READ: usize = 0x4006_2ED8;
const ROM_PROGRAM: usize = 0x4006_2D50;
const ROM_ERASE_SECTOR: usize = 0x4006_2CCC;
const ROM_CONFIGURE: usize = 0x4006_3238;
const ROM_CACHE_FLUSH: usize = 0x4000_9A14;
const ROM_PAGES_CLEAR: usize = 0x4000_95A4;
const ROM_PAGES_SET: usize = 0x4000_95E0;
/// First word of the ROM's description of the flash chip: its device ID.
const ROM_CHIP_ID: usize = 0x3FFA_E270;
/// The word after it: the size of the flash chip in bytes.
const ROM_CHIP_SIZE: usize = 0x3FFA_E274;

type RomRead = unsafe extern "C" fn(u32, *mut u32, i32) -> i32;
type RomProgram = unsafe extern "C" fn(u32, *const u32, i32) -> i32;
type RomErase = unsafe extern "C" fn(u32) -> i32;
type RomConfigure = unsafe extern "C" fn(u32, u32, u32, u32, u32, u32) -> i32;
type RomCore = unsafe extern "C" fn(i32);
type RomPagesSet = unsafe extern "C" fn(i32, i32, u32, u32, i32, i32) -> u32;

/// Names a ROM function by its address.
macro_rules! rom {
    ($address:expr, $signature:ty) => {{
        #[allow(unused_unsafe, reason = "some callers are already in an unsafe block")]
        // SAFETY: the address is this function's fixed entry point in the ESP32 ROM.
        let function = unsafe { core::mem::transmute::<usize, $signature>($address) };
        function
    }};
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlashError {
    /// Not aligned, or not in the flash chip. The ROM was not called.
    Refused(RangeError),
    /// The ROM reported a failure or a timeout.
    Rom(i32),
}

/// Direct flash access, to the whole chip. `auris_boot::RegionFlash` limits it to one part.
pub struct RomFlash(());

impl RomFlash {
    /// # Safety
    /// During an operation, no other code may use the flash commands, the second core must
    /// be stopped, and only interrupt handlers in RAM may run. Once the kernel runs,
    /// `WindowedFlash` in `auris-kernel-esp32` takes care of other threads and of interrupts.
    pub unsafe fn new() -> Self {
        Self(())
    }

    /// Tells the ROM how large the chip is, because it refuses addresses beyond that.
    pub fn configure(&mut self, size: u32) -> Result<(), FlashError> {
        let configure = rom!(ROM_CONFIGURE, RomConfigure);
        // SAFETY: the ROM filled in the device ID when it loaded the bootloader. The rest
        // are the sizes of blocks, sectors and pages, and the status bits, of every
        // flash chip these modules use.
        check(unsafe {
            configure(
                reg::read(ROM_CHIP_ID),
                size,
                0x1_0000,
                0x1000,
                0x100,
                0xFFFF,
            )
        })
    }

    /// How large the chip itself says that it is. The bootloader does not ask, so [`size`](Self::size)
    /// can be more than there is.
    pub fn chip_size(&mut self) -> Option<u32> {
        // SAFETY: promised by `new`.
        layout::chip_size(unsafe { id_uncached() })
    }

    /// The size that `configure` told the ROM. The bootloader does that before a program starts.
    pub fn size(&self) -> u32 {
        // SAFETY: a word in RAM that the ROM set aside for this.
        unsafe { reg::read(ROM_CHIP_SIZE) }
    }

    /// Refuses what the ROM must never see. Every operation here starts with it.
    pub fn check(&self, offset: u32, length: usize, unit: u32) -> Result<(), FlashError> {
        let chip = Region {
            start: 0,
            end: self.size(),
        };
        chip.check(offset, length, unit)
            .map_err(FlashError::Refused)
    }

    /// Reads straight into memory that may only accept whole words.
    ///
    /// # Safety
    /// `to` must be 4-byte aligned, with `length` bytes that nothing else uses.
    pub unsafe fn read_to(
        &mut self,
        from: u32,
        to: *mut u32,
        length: u32,
    ) -> Result<(), FlashError> {
        self.check(from, length as usize, 4)?;
        // SAFETY: the memory is promised by the caller, the rest by `new`.
        check(unsafe { read_uncached(from, to, length as i32) })
    }
}

impl Flash for RomFlash {
    type Error = FlashError;

    fn loadable(&mut self, offset: u32, length: u32) -> Result<bool, FlashError> {
        crate::image::loadable(self, offset, length)
    }

    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), FlashError> {
        self.check(offset, buf.len(), 4)?;
        let mut words = [0u32; 64];
        for (at, part) in (offset..).step_by(256).zip(buf.chunks_mut(256)) {
            // SAFETY: `words` holds 256 bytes, and a part is never longer.
            unsafe { self.read_to(at, words.as_mut_ptr(), part.len() as u32)? };
            // By reference, or a second copy of `words` goes on the stack.
            for (bytes, word) in part.chunks_mut(4).zip(&words) {
                bytes.copy_from_slice(&word.to_le_bytes());
            }
        }
        Ok(())
    }

    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), FlashError> {
        // Goes through RAM, because `data` itself may be in flash.
        self.check(offset, data.len(), 4)?;
        let mut words = [0u32; 64];
        for (at, part) in (offset..).step_by(256).zip(data.chunks(256)) {
            for (word, bytes) in words.iter_mut().zip(part.as_chunks().0) {
                *word = u32::from_le_bytes(*bytes);
            }
            // SAFETY: `words` is in RAM and holds the part. The rest is from `new`.
            check(unsafe { program_uncached(at, words.as_ptr(), part.len() as i32) })?;
        }
        Ok(())
    }

    fn erase_sector(&mut self, offset: u32) -> Result<(), FlashError> {
        let size = LAYOUT.sector_size;
        self.check(offset, size as usize, size)?;
        // SAFETY: promised by `new`.
        check(unsafe { erase_uncached(offset / size) })
    }

    #[cfg(feature = "signed-start")]
    fn start_key(&mut self) -> Option<&mut dyn auris_boot::StartKey> {
        Some(self)
    }
}

fn check(status: i32) -> Result<(), FlashError> {
    if status == 0 {
        Ok(())
    } else {
        Err(FlashError::Rom(status))
    }
}

/// Turns the cache off and returns its setting.
///
/// # Safety
/// The caller must run from RAM and keep to the rules of [`RomFlash::new`].
#[inline(always)]
unsafe fn cache_off() -> u32 {
    // SAFETY: a fetch in progress must finish first, and state 1 means idle.
    unsafe {
        let control = reg::read(CACHE_CONTROL);
        if control & CACHE_ENABLE != 0 {
            while (reg::read(CACHE_STATE) >> 7) & 0xFFF != 1 {}
            reg::write(CACHE_CONTROL, control & !CACHE_ENABLE);
        }
        control
    }
}

/// # Safety
/// `control` must come from [`cache_off`], or turn the cache on with all pages mapped.
#[inline(always)]
unsafe fn cache_restore(control: u32) {
    // SAFETY: the caller chose a setting that fits the mapped pages. The write is still on its way when the
    // next instruction runs, and that one may be in flash. Reading back waits for it.
    unsafe {
        reg::write(CACHE_CONTROL, control);
        while reg::read(CACHE_CONTROL) & CACHE_ENABLE != control & CACHE_ENABLE {}
    }
}

// These stay separate and free of branches on data, so the compiler has no reason
// to put a table in flash. `build.rs` refuses a build without optimisation, which would call
// into flash here.

#[inline(never)]
#[unsafe(link_section = ".rwtext.auris.read")]
unsafe extern "C" fn read_uncached(from: u32, to: *mut u32, length: i32) -> i32 {
    // SAFETY: this function is in RAM, and the callers keep the other rules.
    unsafe {
        let control = cache_off();
        let status = rom!(ROM_READ, RomRead)(from, to, length);
        cache_restore(control);
        status
    }
}

#[inline(never)]
#[unsafe(link_section = ".rwtext.auris.id")]
unsafe extern "C" fn id_uncached() -> u32 {
    // SAFETY: as in `read_uncached`. The command only reads, and its bit goes away when it is done. The
    // chip is not busy, because each operation of the ROM waits until it has finished.
    unsafe {
        let control = cache_off();
        reg::write(COMMAND, COMMAND_READ_ID);
        while reg::read(COMMAND) != 0 {}
        let id = reg::read(ANSWER);
        cache_restore(control);
        id
    }
}

#[inline(never)]
#[unsafe(link_section = ".rwtext.auris.program")]
unsafe extern "C" fn program_uncached(to: u32, from: *const u32, length: i32) -> i32 {
    // SAFETY: as in `read_uncached`. The flush drops the old contents from the cache.
    unsafe {
        let control = cache_off();
        let status = rom!(ROM_PROGRAM, RomProgram)(to, from, length);
        rom!(ROM_CACHE_FLUSH, RomCore)(0);
        cache_restore(control);
        status
    }
}

#[inline(never)]
#[unsafe(link_section = ".rwtext.auris.erase")]
unsafe extern "C" fn erase_uncached(sector: u32) -> i32 {
    // SAFETY: as in `program_uncached`.
    unsafe {
        let control = cache_off();
        let status = rom!(ROM_ERASE_SECTOR, RomErase)(sector);
        rom!(ROM_CACHE_FLUSH, RomCore)(0);
        cache_restore(control);
        status
    }
}

/// Forgets every flash page that was mapped, and leaves the cache off.
///
/// # Safety
/// Nothing may be running from flash.
pub unsafe fn unmap_all() {
    // SAFETY: promised by the caller.
    unsafe {
        cache_off();
        rom!(ROM_CACHE_FLUSH, RomCore)(0);
        rom!(ROM_PAGES_CLEAR, RomCore)(0);
    }
}

/// Maps whole pages of flash into core 0's address space.
///
/// # Safety
/// The cache must be off.
pub unsafe fn map(address: u32, flash: u32, pages: u32) -> Result<(), FlashError> {
    // SAFETY: promised by the caller. The page size is in KiB.
    let status =
        unsafe { rom!(ROM_PAGES_SET, RomPagesSet)(0, 0, address, flash, 64, pages as i32) };
    check(status as i32)
}

/// Turns the cache on for constants and code in flash. The next instruction may be in flash.
///
/// # Safety
/// [`map`] must have mapped everything that will be used.
pub unsafe fn cache_on() {
    // SAFETY: promised by the caller. Bits 0 and 4 block code and constants.
    unsafe {
        rom!(ROM_CACHE_FLUSH, RomCore)(0);
        reg::write(CACHE_MASK, reg::read(CACHE_MASK) & !(1 | (1 << 4)));
        cache_restore(reg::read(CACHE_CONTROL) | CACHE_ENABLE);
    }
}

/// The slot this firmware was started from, read from the page behind its constants.
pub fn running_slot() -> Option<Slot> {
    // SAFETY: reading the page table changes nothing. Entry 0 is address 0x3F400000.
    let flash = unsafe { reg::read(PAGE_TABLE) } * PAGE;
    LAYOUT.slots().iter().copied().find(|&slot| {
        let start = LAYOUT.slot(slot);
        (start..start + LAYOUT.slot_size).contains(&flash)
    })
}
