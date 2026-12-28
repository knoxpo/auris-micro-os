//! The part of Auris OTA on the device that is the same on every processor.
//!
//! [`Device::begin`] checks a signed [`Manifest`], [`Update::write`] puts the image into the
//! slot that is not running, and [`Update::finish`] checks and selects it. The restart, the
//! self-test and `auris_boot::confirm` belong to the program. How the bytes arrive does not
//! matter here.
//!
//! - **Nothing is written before every check has passed.** Without a [`Verifier`] there is no
//!   [`Device`], and without its yes there is no [`Update`].
//! - **The running slot is never changed**, and it stays the one that starts until `finish`
//!   selects the other one. While the running firmware is on trial, no update begins, because
//!   the other slot is the way back.
//! - **The flash can refuse the rest.** [`Device::limit`] gives a view of flash that an update can
//!   use, and that can write nowhere else. Use it for every call here.
//! - **With one slot, every update is refused.** There is no other slot to write, so a cable is the
//!   only way.
//! - **Versions only go up.** The version that runs is refused, and so is every older one.
//!   A newer version that failed its trial may be sent again.
//! - **The security epoch only goes up too**, if the program keeps it with [`epoch`].
//! - **After a break**, call `begin` again with the same manifest and go on at
//!   [`Update::written`]. What is already in the slot is read back and compared first. If the
//!   manifest differs in any byte, or the slot does not match, the update starts from zero.
//!
//! Each `write` erases at most one sector of the slot, so the caller decides how much time the
//! radio gets in between. The first one also erases the record of the old image. Every 64 KiB it
//! saves the progress, which now and then erases one more sector.
#![no_std]
#![forbid(unsafe_code)]

pub mod epoch;
mod keys;
mod manifest;
mod progress;

use auris_boot::{Flash, IMAGE_RECORD_LEN, ImageRecord, Layout, Region, RegionFlash, Slot};
pub use auris_signature::PUBLIC_KEY_LEN;
pub use keys::Keys;
pub use manifest::{Boards, MAX_MANIFEST, Manifest};
use progress::{Log, Record};
use sha2::{Digest, Sha256};

/// Progress is saved each time this much more of the image is in flash, and at its end.
pub const SAVE_EVERY: u32 = 64 * 1024;

/// The two numbers of an ECDSA P-256 signature, r and then s, each with the highest byte first.
pub type Signature = [u8; 64];

/// Checks signatures with a reviewed library. Auris has no cryptography of its own.
///
/// [`Keys`] is the one for products. Tests may have others.
pub trait Verifier {
    /// Whether `signature` is a valid ECDSA P-256 signature of the SHA-256 of `message`, by the
    /// key with this ID. An unknown key is a no.
    fn verify(&self, key: u32, message: &[u8], signature: &Signature) -> bool;
}

/// What an update has to fit to.
pub struct Device<'a, V> {
    pub layout: Layout,
    /// Whole sectors for the progress of an update, at least two. Nothing else may use them.
    /// Without them, the device cannot update itself.
    pub progress: Option<Region>,
    /// The slot that the bootloader started.
    pub running: Slot,
    pub product: &'a str,
    pub board_revision: u16,
    /// The highest security epoch that this device has confirmed, as [`epoch::raise`] returns it.
    pub epoch: u32,
    pub bootloader: u32,
    pub flash_layout: u32,
    pub verifier: V,
}

/// Why an update was refused. Flash was not changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// This device has only one slot, or no place for the progress. It takes no update at all.
    NoUpdates,
    /// The manifest is damaged, or its format is not known here.
    Manifest,
    Signature,
    Product,
    BoardRevision,
    Target,
    /// The image does not fit into a slot, or its size is not a multiple of 4.
    Size,
    /// This version is already running.
    SameVersion,
    OlderVersion,
    OlderEpoch,
    /// The image needs a newer bootloader.
    Bootloader,
    FlashLayout,
    /// The program said no.
    NotReady(NotReady),
}

/// Why the device cannot update now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotReady {
    Busy,
    Power,
    OutputActive,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error<E> {
    Refused(Refusal),
    /// From flash or from the boot records. `NotConfirmed` means that the running firmware is
    /// still on trial, and `InvalidImage` that a slot does not hold a good image.
    Boot(auris_boot::Error<E>),
    /// The next bytes must be the ones from this offset.
    Offset(u32),
    /// The bytes are not a multiple of 4, or go past the end of the sector or of the image.
    Length,
    /// The image is not the one in the manifest. It has to be sent again, from offset 0.
    WrongImage,
}

impl<E> From<Refusal> for Error<E> {
    fn from(refusal: Refusal) -> Self {
        Error::Refused(refusal)
    }
}

impl<E> From<auris_boot::Error<E>> for Error<E> {
    fn from(error: auris_boot::Error<E>) -> Self {
        Error::Boot(error)
    }
}

impl<E> Error<E> {
    fn flash(error: E) -> Self {
        Error::Boot(auris_boot::Error::Flash(error))
    }
}

impl<V> Device<'_, V> {
    /// The flash that this device needs for an update, and for its confirmation after the
    /// restart. It reads and writes the other slot, the progress and the slot choice, only reads
    /// the running slot, and refuses everything else. `pause` is as in [`RegionFlash`].
    pub fn limit<'f, F: Flash, P: FnMut()>(
        &self,
        flash: &'f mut F,
        pause: P,
    ) -> RegionFlash<'f, F, P, 4> {
        RegionFlash::for_update(flash, &self.layout, self.running, self.progress, pause)
    }
}

impl<V: Verifier> Device<'_, V> {
    /// Checks an update, then asks `ready` whether the device may update now: it is idle, has
    /// enough power and no output is active. Only then flash is written for the first time.
    ///
    /// The signature check needs much stack. A thread that called this used up to
    /// 8,668 bytes on the ESP32, so give it 16 KiB.
    pub fn begin<F: Flash>(
        &self,
        flash: &mut F,
        manifest: &[u8],
        signature: &Signature,
        ready: impl FnOnce(&Manifest) -> Result<(), NotReady>,
    ) -> Result<Update, Error<F::Error>> {
        let layout = &self.layout;
        let (Some(_), Some(progress)) = (&layout.slot_b, self.progress) else {
            return Err(Refusal::NoUpdates.into());
        };
        let m = Manifest::decode(manifest).ok_or(Refusal::Manifest)?;
        if !self.verifier.verify(m.key, manifest, signature) {
            return Err(Refusal::Signature.into());
        }
        let running = auris_boot::check_image(flash, layout, self.running)
            .map_err(Error::flash)?
            .ok_or(auris_boot::Error::InvalidImage)?;
        self.check(&m, running.version)?;
        ready(&m).map_err(Refusal::NotReady)?;

        auris_boot::keep(flash, layout, self.running)?;
        let (log, saved) = Log::open(flash, progress, layout.sector_size).map_err(Error::flash)?;
        let mut update = Update {
            layout: *layout,
            slot: self.running.other(),
            image: ImageRecord {
                target: m.target,
                length: m.size,
                version: m.version,
                sha256: m.sha256,
            },
            manifest: Sha256::digest(manifest).into(),
            written: 0,
            hash: Sha256::new(),
            log,
        };
        if let Some(saved) = saved {
            update.resume(flash, &saved).map_err(Error::flash)?;
        }
        // Only `finish` may write the record. Without anything in the slot, the first `write` erases
        // it. So many updates that only begin do not wear out its sector.
        let at = layout.image_record(update.slot);
        let mut record = [0xFF; IMAGE_RECORD_LEN];
        if update.written > 0 {
            flash.read(at, &mut record).map_err(Error::flash)?;
        }
        if record != [0xFF; IMAGE_RECORD_LEN] {
            flash.erase_sector(at).map_err(Error::flash)?;
        }
        Ok(update)
    }

    fn check(&self, m: &Manifest, running: [u16; 3]) -> Result<(), Refusal> {
        let max = self.layout.max_image();
        for (good, refusal) in [
            (m.product == self.product, Refusal::Product),
            (
                m.boards.as_slice().contains(&self.board_revision),
                Refusal::BoardRevision,
            ),
            (m.target == self.layout.target, Refusal::Target),
            (
                (1..=max).contains(&m.size) && m.size.is_multiple_of(4),
                Refusal::Size,
            ),
            (m.version != running, Refusal::SameVersion),
            (m.version > running, Refusal::OlderVersion),
            (m.epoch >= self.epoch, Refusal::OlderEpoch),
            (m.oldest_bootloader <= self.bootloader, Refusal::Bootloader),
            (m.flash_layout == self.flash_layout, Refusal::FlashLayout),
        ] {
            if !good {
                return Err(refusal);
            }
        }
        Ok(())
    }
}

/// An update that passed all checks and is being received.
///
/// It may be dropped at any time. The next [`Device::begin`] goes on where the progress was
/// saved last.
pub struct Update {
    layout: Layout,
    /// The slot that is written. Never the running one.
    slot: Slot,
    /// Goes into flash once the slot holds this image.
    image: ImageRecord,
    /// SHA-256 of the manifest.
    manifest: [u8; 32],
    written: u32,
    /// Of the bytes up to `written`.
    hash: Sha256,
    log: Log,
}

impl Update {
    /// How much of the image is in flash, so also the offset of the next bytes.
    pub fn written(&self) -> u32 {
        self.written
    }

    /// Whether this update began with exactly this manifest.
    pub fn is_of(&self, manifest: &[u8]) -> bool {
        self.manifest == <[u8; 32]>::from(Sha256::digest(manifest))
    }

    /// Goes on from saved progress, if it is of this manifest and the slot still holds it.
    fn resume<F: Flash>(&mut self, flash: &mut F, saved: &Record) -> Result<(), F::Error> {
        if saved.manifest != self.manifest || saved.written > self.image.length {
            return Ok(());
        }
        let mut hash = Sha256::new();
        auris_boot::hash_flash(flash, self.layout.slot(self.slot), saved.written, &mut hash)?;
        if digest(&hash) == saved.content {
            self.written = saved.written;
            self.hash = hash;
        }
        Ok(())
    }

    /// Writes the bytes of the image from `offset`, which must be [`written`](Self::written).
    ///
    /// The length is a multiple of 4, and the bytes stay within one sector. A whole sector at a
    /// time is fastest, but smaller parts need no buffer. After a flash error, call `begin`
    /// again.
    pub fn write<F: Flash>(
        &mut self,
        flash: &mut F,
        offset: u32,
        data: &[u8],
    ) -> Result<(), Error<F::Error>> {
        if offset != self.written {
            return Err(Error::Offset(self.written));
        }
        let sector = self.layout.sector_size;
        let room = (sector - offset % sector).min(self.image.length - offset);
        if data.is_empty() || !data.len().is_multiple_of(4) || data.len() > room as usize {
            return Err(Error::Length);
        }
        self.store(flash, data).map_err(Error::flash)
    }

    fn store<F: Flash>(&mut self, flash: &mut F, data: &[u8]) -> Result<(), F::Error> {
        if self.written == 0 {
            // The old record goes first, so it can never vouch for the new image.
            flash.erase_sector(self.layout.image_record(self.slot))?;
        }
        let at = self.layout.slot(self.slot) + self.written;
        if at.is_multiple_of(self.layout.sector_size) {
            flash.erase_sector(at)?;
        }
        flash.program(at, data)?;
        self.hash.update(data);
        self.written += data.len() as u32;
        if self.written.is_multiple_of(SAVE_EVERY) || self.written == self.image.length {
            let content = digest(&self.hash);
            self.log.add(flash, self.written, self.manifest, content)?;
        }
        Ok(())
    }

    /// Reads the whole image back, compares it with the manifest, and selects its slot for a
    /// trial at the next reset. Restarting is left to the program.
    pub fn finish<F: Flash>(&mut self, flash: &mut F) -> Result<(), Error<F::Error>> {
        if self.written != self.image.length {
            return Err(Error::Offset(self.written));
        }
        let mut hash = Sha256::new();
        auris_boot::hash_flash(
            flash,
            self.layout.slot(self.slot),
            self.image.length,
            &mut hash,
        )
        .map_err(Error::flash)?;
        if digest(&hash) != self.image.sha256 {
            // Otherwise the next try would resume with the same wrong bytes.
            self.written = 0;
            self.hash = Sha256::new();
            let content = digest(&self.hash);
            self.log
                .add(flash, 0, self.manifest, content)
                .map_err(Error::flash)?;
            return Err(Error::WrongImage);
        }
        flash
            .program(self.layout.image_record(self.slot), &self.image.to_bytes())
            .map_err(Error::flash)?;
        Ok(auris_boot::select(flash, &self.layout, self.slot)?)
    }
}

/// The hash so far. It can go on after that.
fn digest(hash: &Sha256) -> [u8; 32] {
    hash.clone().finalize().into()
}
