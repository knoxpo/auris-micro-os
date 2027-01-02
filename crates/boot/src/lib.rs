//! The part of the Auris bootloader that is the same on every processor.
//!
//! It decides which slot to start and goes back to the last good one when an update fails. A port
//! supplies [`Flash`] and starts what [`choose`] returns. Nothing here knows the chip or its programs.
//!
//! Two kinds of record live in flash:
//! - An image record in the last sector of each slot says how long the program is and
//!   what it hashes to. It is written last, so a half-written slot never passes.
//! - Two selection sectors, used in turn, say which slot was selected last. After the
//!   erase, a state change only clears bits, so it never needs a second erase.
//!
//! A device without room for slot B has only the first kind. It starts slot A if that is whole, and
//! otherwise nothing. There is no trial and no way back.
//! When nothing can start, [`recovery`] takes a new program over a cable.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod record;
pub mod recovery;
mod region;

pub use record::{
    BOOTLOADER_MARK_LEN, IMAGE_RECORD_LEN, ImageRecord, SELECTION_RECORD_LEN, Selection,
    bootloader_mark, bootloader_number, crc32,
};
pub use region::{READ_BEFORE_PAUSE, RangeError, Region, RegionError, RegionFlash};
use sha2::{Digest, Sha256};

/// Flash as the bootloader needs it. Offsets are from the start of flash. They and lengths are
/// multiples of 4. `program` can only turn 1 bits into 0.
pub trait Flash {
    type Error;
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), Self::Error>;
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), Self::Error>;
    fn erase_sector(&mut self, offset: u32) -> Result<(), Self::Error>;
    /// Whether the port could load this program. Its hash has matched, so it was made wrong if not.
    ///
    /// Not through `dyn`, so that a disk for files does not bring this code into a program.
    fn loadable(&mut self, _offset: u32, _length: u32) -> Result<bool, Self::Error>
    where
        Self: Sized,
    {
        Ok(true)
    }
    /// The key that programs have to be signed with. Without one, every whole program may start.
    #[cfg(feature = "signed-start")]
    fn start_key(&mut self) -> Option<&mut dyn StartKey> {
        None
    }
}

impl<F: Flash> Flash for &mut F {
    type Error = F::Error;

    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), F::Error> {
        (**self).read(offset, buf)
    }

    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), F::Error> {
        (**self).program(offset, data)
    }

    fn erase_sector(&mut self, offset: u32) -> Result<(), F::Error> {
        (**self).erase_sector(offset)
    }

    fn loadable(&mut self, offset: u32, length: u32) -> Result<bool, F::Error> {
        (**self).loadable(offset, length)
    }
}

/// For reading and writing. It cannot ask the port about a program, so it calls none loadable.
impl<E> Flash for &mut (dyn Flash<Error = E> + '_) {
    type Error = E;

    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), E> {
        (**self).read(offset, buf)
    }

    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), E> {
        (**self).program(offset, data)
    }

    fn erase_sector(&mut self, offset: u32) -> Result<(), E> {
        (**self).erase_sector(offset)
    }

    fn loadable(&mut self, _offset: u32, _length: u32) -> Result<bool, E> {
        Ok(false)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    A,
    B,
}

impl Slot {
    pub const ALL: [Slot; 2] = [Slot::A, Slot::B];

    pub fn other(self) -> Slot {
        match self {
            Slot::A => Slot::B,
            Slot::B => Slot::A,
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// Where things are in flash, and which target this device accepts.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub slot_a: u32,
    /// What updates with a trial need. Without it, there is only slot A.
    pub slot_b: Option<SlotB>,
    pub slot_size: u32,
    pub sector_size: u32,
    /// An image built for another target is never started.
    pub target: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct SlotB {
    pub start: u32,
    /// Two whole sectors for the selection records.
    pub selection: [u32; 2],
}

impl Layout {
    /// The slots that there are.
    pub fn slots(&self) -> &'static [Slot] {
        if self.slot_b.is_some() {
            &Slot::ALL
        } else {
            &[Slot::A]
        }
    }

    /// # Panics
    /// For slot B in a layout without one.
    pub fn slot(&self, slot: Slot) -> u32 {
        match (slot, &self.slot_b) {
            (Slot::A, _) => self.slot_a,
            (Slot::B, Some(b)) => b.start,
            (Slot::B, None) => panic!("this layout has no slot B"),
        }
    }

    /// The whole slot with its image record. An update gets the one that does not run.
    pub fn slot_region(&self, slot: Slot) -> Region {
        Region::new(self.slot(slot), self.slot(slot) + self.slot_size)
    }

    /// The image record sits at the start of the slot's last sector.
    pub fn image_record(&self, slot: Slot) -> u32 {
        self.slot(slot) + self.max_image()
    }

    pub fn max_image(&self) -> u32 {
        self.slot_size - self.sector_size
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// This slot was selected and has confirmed that it works.
    Confirmed,
    /// First start after an update. It must confirm, or the next start goes back.
    Trial,
    /// Nothing usable was selected, so this is simply a slot with a valid image. With one slot,
    /// it is always this.
    Fallback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub slot: Slot,
    pub image: ImageRecord,
    pub reason: Reason,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error<E> {
    Flash(E),
    /// No slot holds an image that may start. See [`recovery`].
    NothingToStart,
    /// The slot does not hold a complete, matching image.
    InvalidImage,
    /// There is no trial of this slot to confirm, or there are no trials because there is only
    /// one slot.
    NotOnTrial,
    /// The running firmware is itself on trial. The other slot is still needed to go back.
    NotConfirmed,
    /// Flash did not keep what was written.
    WriteFailed,
}

impl<E> From<E> for Error<E> {
    fn from(e: E) -> Self {
        Error::Flash(e)
    }
}

/// Picks the slot to start. Call once per reset: it uses up an update's one trial.
///
/// It reads the program in each slot at most once, because that takes most of the time that the
/// watchdog allows.
pub fn choose<F: Flash>(flash: &mut F, layout: &Layout) -> Result<Choice, Error<F::Error>> {
    let Some(slot_b) = &layout.slot_b else {
        let image = check_image(flash, layout, Slot::A)?.ok_or(Error::NothingToStart)?;
        return Ok(Choice {
            slot: Slot::A,
            image,
            reason: Reason::Fallback,
        });
    };
    let mut checked = [None; 2];
    let mut image_in = |flash: &mut F, slot: Slot| -> Result<_, F::Error> {
        if checked[slot.index()].is_none() {
            checked[slot.index()] = Some(check_image(flash, layout, slot)?);
        }
        Ok(checked[slot.index()].flatten())
    };
    let mut refused = [false; 2];
    // The newest slot that was refused, and the record that still has to say so.
    let mut newest_refused = None;
    let mut failed = None;

    for (offset, selection) in selections(flash, slot_b)?.into_iter().flatten() {
        let slot = selection.slot;
        if selection.rejected {
            refused[slot.index()] = true;
            newest_refused.get_or_insert(slot);
            continue;
        }
        if selection.tried && !selection.confirmed {
            // It had its one start and did not confirm. That is only written down once
            // there is something else to start.
            refused[slot.index()] = true;
            newest_refused.get_or_insert(slot);
            failed.get_or_insert((offset, slot));
            continue;
        }
        let Some(image) = image_in(flash, slot)? else {
            continue;
        };
        if selection.confirmed {
            reject(flash, failed, slot)?;
            return Ok(Choice {
                slot,
                image,
                reason: Reason::Confirmed,
            });
        }
        // Start it only if the mark really is in flash. Otherwise a broken image could
        // be tried for ever.
        if set_flag(flash, offset + record::TRIED_AT)? {
            reject(flash, failed, slot)?;
            return Ok(Choice {
                slot,
                image,
                reason: Reason::Trial,
            });
        }
        refused[slot.index()] = true;
        newest_refused.get_or_insert(slot);
    }

    // A refused slot is still better than nothing, for example when the power went before
    // the only image could confirm. The one that failed last comes last.
    let last = newest_refused.unwrap_or(Slot::B);
    let order = [last.other(), last];
    let accepted = order.iter().filter(|s| !refused[s.index()]);
    let others = order.iter().filter(|s| refused[s.index()]);
    for &slot in accepted.chain(others) {
        if let Some(image) = image_in(flash, slot)? {
            reject(flash, failed, slot)?;
            return Ok(Choice {
                slot,
                image,
                reason: Reason::Fallback,
            });
        }
    }
    Err(Error::NothingToStart)
}

/// Writes down that a trial failed, now that `starting` is started instead.
fn reject<F: Flash>(
    flash: &mut F,
    failed: Option<(u32, Slot)>,
    starting: Slot,
) -> Result<(), F::Error> {
    match failed {
        Some((offset, slot)) if slot != starting => {
            flash.program(offset + record::REJECTED_AT, &record::SET)
        }
        _ => Ok(()),
    }
}

/// Selects a slot for a trial at the next reset. The slot must hold a valid image.
///
/// The record of the version to go back to is left alone.
pub fn select<F: Flash>(flash: &mut F, layout: &Layout, slot: Slot) -> Result<(), Error<F::Error>> {
    let slot_b = layout.slot_b.as_ref().ok_or(Error::NotOnTrial)?;
    if check_image(flash, layout, slot)?.is_none() {
        return Err(Error::InvalidImage);
    }
    let current = selections(flash, slot_b)?;

    // Keep the record we would go back to: the newest one for the other slot that was
    // not refused. With none, overwrite the oldest.
    let keep = current
        .iter()
        .flatten()
        .find(|(_, s)| s.slot != slot && s.confirmed && !s.rejected)
        .or(current[0].as_ref())
        .map(|(offset, _)| *offset);
    let offset = if keep == Some(slot_b.selection[0]) {
        slot_b.selection[1]
    } else {
        slot_b.selection[0]
    };

    flash.erase_sector(offset)?;
    let bytes = Selection::new(next_sequence(&current), slot).to_bytes();
    flash.program(offset, &bytes)?;
    written(flash, offset, &bytes)
}

/// Makes sure that every reset starts `running` again until [`select`]. Call it before the
/// other slot is changed.
///
/// Without this, an old selection of the other slot could start a new image there with no
/// trial. It writes only if `running` is not already the confirmed choice, for example after
/// the first start from a cable, and refuses while `running` is on trial. With one slot there is
/// nothing else to change, so it refuses there too.
pub fn keep<F: Flash>(
    flash: &mut F,
    layout: &Layout,
    running: Slot,
) -> Result<(), Error<F::Error>> {
    let slot_b = layout.slot_b.as_ref().ok_or(Error::NotOnTrial)?;
    let current = selections(flash, slot_b)?;
    match current.iter().flatten().find(|(_, s)| !s.rejected) {
        Some((_, s)) if s.slot == running && s.confirmed => return Ok(()),
        Some((_, s)) if s.slot == running => return Err(Error::NotConfirmed),
        _ => {}
    }
    // Overwrite the older record, or an empty one.
    let offset = match current[0] {
        Some((newest, _)) if newest == slot_b.selection[0] => slot_b.selection[1],
        _ => slot_b.selection[0],
    };
    let selection = Selection {
        tried: true,
        confirmed: true,
        ..Selection::new(next_sequence(&current), running)
    };
    let bytes = selection.to_bytes();
    flash.erase_sector(offset)?;
    // The state goes first. The record counts only once its start is there too, so a cut in
    // between cannot leave `running` on trial.
    let (start, state) = bytes.split_at(record::TRIED_AT as usize);
    flash.program(offset + record::TRIED_AT, state)?;
    flash.program(offset, start)?;
    written(flash, offset, &bytes)
}

/// Called by firmware on trial once its self-test passes. Safe to call again.
pub fn confirm<F: Flash>(
    flash: &mut F,
    layout: &Layout,
    slot: Slot,
) -> Result<(), Error<F::Error>> {
    let slot_b = layout.slot_b.as_ref().ok_or(Error::NotOnTrial)?;
    let newest = selections(flash, slot_b)?
        .into_iter()
        .flatten()
        .find(|(_, s)| !s.rejected);
    match newest {
        Some((_, s)) if s.slot == slot && s.confirmed => Ok(()),
        Some((offset, s)) if s.slot == slot && s.tried => {
            if set_flag(flash, offset + record::CONFIRMED_AT)? {
                Ok(())
            } else {
                Err(Error::WriteFailed)
            }
        }
        _ => Err(Error::NotOnTrial),
    }
}

/// Whether the running slot still has to confirm that it works.
pub fn on_trial<F: Flash>(flash: &mut F, layout: &Layout, running: Slot) -> Result<bool, F::Error> {
    let Some(slot_b) = &layout.slot_b else {
        return Ok(false);
    };
    let current = selections(flash, slot_b)?;
    let newest = current.iter().flatten().find(|(_, s)| !s.rejected);
    Ok(newest.is_some_and(|(_, s)| s.slot == running && !s.confirmed))
}

/// Whether the running slot has shown that it works. So has a program that a cable wrote, and one on a
/// device without slot B.
///
/// A cable leaves no slot selected, or in a [`recovery`] the slot choice from before. That can still name
/// the other slot, which then holds nothing that starts. But if it says that the running slot failed its
/// trial, this one does not count: the slot may still hold that version.
pub fn is_confirmed<F: Flash>(
    flash: &mut F,
    layout: &Layout,
    running: Slot,
) -> Result<bool, F::Error> {
    let Some(slot_b) = &layout.slot_b else {
        return Ok(true);
    };
    let current = selections(flash, slot_b)?;
    let known = || current.iter().flatten().map(|(_, s)| s);
    Ok(match known().find(|s| !s.rejected) {
        Some(s) if s.slot == running => s.confirmed,
        // The bootloader would have started the other slot if it could.
        Some(s) => {
            let on_trial = s.tried && !s.confirmed;
            !on_trial && known().all(|s| s.slot != running || (s.confirmed && !s.rejected))
        }
        None => current == [None; 2],
    })
}

/// Returns the slot's image record if the image is complete, intact, for this target and
/// one that the port can load.
pub fn check_image<F: Flash>(
    flash: &mut F,
    layout: &Layout,
    slot: Slot,
) -> Result<Option<ImageRecord>, F::Error> {
    let mut bytes = [0; IMAGE_RECORD_LEN];
    flash.read(layout.image_record(slot), &mut bytes)?;
    let Some(image) = ImageRecord::from_bytes(&bytes) else {
        return Ok(None);
    };
    Ok(holds(flash, layout, slot, &image)?.then_some(image))
}

/// Whether the slot holds the image that this record describes, and it may start here.
fn holds<F: Flash>(
    flash: &mut F,
    layout: &Layout,
    slot: Slot,
    image: &ImageRecord,
) -> Result<bool, F::Error> {
    if image.target != layout.target
        || image.length == 0
        || image.length > layout.max_image()
        || !image.length.is_multiple_of(4)
    {
        return Ok(false);
    }

    let mut hash = Sha256::new();
    #[cfg(not(feature = "signed-start"))]
    hash_flash(flash, layout.slot(slot), image.length, &mut hash)?;
    #[cfg(feature = "signed-start")]
    if !signed::hash_image(flash, layout.slot(slot), image, &mut hash)? {
        return Ok(false);
    }
    let digest: [u8; 32] = hash.finalize().into();
    Ok(digest == image.sha256 && flash.loadable(layout.slot(slot), image.length)?)
}

/// Adds `length` bytes of flash to a hash. The length is a multiple of 4.
pub fn hash_flash<F: Flash>(
    flash: &mut F,
    offset: u32,
    length: u32,
    hash: &mut Sha256,
) -> Result<(), F::Error> {
    let mut chunk = [0; 1024];
    let mut done = 0;
    while done < length {
        let n = (length - done).min(chunk.len() as u32);
        let part = &mut chunk[..n as usize];
        flash.read(offset + done, part)?;
        hash.update(&*part);
        done += n;
    }
    Ok(())
}

type Found = Option<(u32, Selection)>;

/// Both selection records with their offsets, newest first. Damaged ones are left out.
fn selections<F: Flash>(flash: &mut F, slot_b: &SlotB) -> Result<[Found; 2], F::Error> {
    let mut found = [None; 2];
    for (entry, offset) in found.iter_mut().zip(slot_b.selection) {
        let mut bytes = [0; SELECTION_RECORD_LEN];
        flash.read(offset, &mut bytes)?;
        *entry = Selection::from_bytes(&bytes).map(|s| (offset, s));
    }
    let swap = match (&found[0], &found[1]) {
        (Some((_, a)), Some((_, b))) => b.is_newer_than(a),
        (None, Some(_)) => true,
        _ => false,
    };
    if swap {
        found.swap(0, 1);
    }
    Ok(found)
}

fn next_sequence(current: &[Found; 2]) -> u32 {
    current[0].map_or(0, |(_, newest)| newest.sequence.wrapping_add(1))
}

/// Reads a selection record back.
fn written<F: Flash>(
    flash: &mut F,
    offset: u32,
    bytes: &[u8; SELECTION_RECORD_LEN],
) -> Result<(), Error<F::Error>> {
    let mut back = [0; SELECTION_RECORD_LEN];
    flash.read(offset, &mut back)?;
    if back == *bytes {
        Ok(())
    } else {
        Err(Error::WriteFailed)
    }
}

/// Clears one state word and reports whether flash kept it.
fn set_flag<F: Flash>(flash: &mut F, offset: u32) -> Result<bool, F::Error> {
    flash.program(offset, &record::SET)?;
    let mut back = [0xFF; 4];
    flash.read(offset, &mut back)?;
    Ok(back == record::SET)
}

#[cfg(feature = "signed-start")]
mod signed;
#[cfg(feature = "signed-start")]
pub use signed::{SIGNATURE_LEN, SIGNED_BY, STATEMENT_LEN, Signature, StartKey, statement};
