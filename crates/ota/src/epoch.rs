//! Keeps the lowest security epoch that a device accepts in its settings.
//!
//! A release that fixes a security problem gets a higher epoch than those before it. Once a device
//! has confirmed it, the device takes no update with a lower one.
//!
//! **This stops accidents, and nobody who has the board in hand.** The number lies in ordinary
//! flash. With a cable, everybody can erase it, or write any old program.

use auris_boot::{Flash, Region, RegionError, RegionFlash, Slot};
use auris_storage::{Error, Key, Kind, Owner, SYSTEM_OWNERS, Storage};
use sha2::{Digest, Sha256};

/// The security epoch of a program. It lies in the image with a mark in front, so that
/// `auris ota sign` finds it and writes the same number into the manifest. Otherwise a device could
/// take a release for its epoch, and then keep another one.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Epoch {
    mark: [u8; 12],
    number: [u8; 4],
}

const MARK: [u8; 12] = *b"\x01AurisEpoch\x01";

/// The image names more than one epoch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ambiguous;

impl Epoch {
    pub const fn new(number: u32) -> Self {
        Self {
            mark: MARK,
            number: number.to_le_bytes(),
        }
    }

    pub const fn number(&self) -> u32 {
        u32::from_le_bytes(self.number)
    }

    /// Finds the epoch of the program in this image. A program that takes no updates names none.
    pub fn in_image(image: &[u8]) -> Result<Option<u32>, Ambiguous> {
        let mut found = None;
        for bytes in image.windows(size_of::<Self>()) {
            if let Some(number) = bytes.strip_prefix(&MARK) {
                let number = number.try_into().map(u32::from_le_bytes).ok();
                if found.is_some() && found != number {
                    return Err(Ambiguous);
                }
                found = number;
            }
        }
        Ok(found)
    }
}

const OWNER: Owner = Owner::new(SYSTEM_OWNERS + 1, 1);
/// The start of the SHA-256 of the product name, then the number.
const KEY: Key = Key::setting(OWNER, 1, 8);

/// What the settings say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lowest {
    /// The lowest epoch that the device accepts, for [`Device::epoch`](crate::Device::epoch).
    pub epoch: u32,
    /// The settings were empty or damaged, so a higher number may be gone. Also true at the first
    /// start of a new device.
    pub lost: bool,
}

/// Returns the lowest epoch that the device accepts from releases of `product`. `own` is that of the
/// program that runs. If it is higher than the stored one, and this program is confirmed, it is stored
/// first.
///
/// Call it at each start, and again after `auris_boot::confirm`. If the power goes between the
/// confirmation and this, the next start makes up for it. While the program is on trial, nothing
/// is raised, so the version before stays welcome.
///
/// A number that another product left does not count, because its epochs have nothing to do with these.
/// It is replaced once this product stores one.
///
/// The store has room of its own for this number, also if the program has filled it. So an error
/// means that flash does not work, or that another Auris wrote the settings.
pub fn raise<F: Flash>(
    storage: &mut Storage,
    flash: &mut F,
    layout: &auris_boot::Layout,
    running: Slot,
    product: &str,
    own: u32,
) -> Result<Lowest, Error<F::Error>> {
    let confirmed = auris_boot::is_confirmed(flash, layout, running)?;
    raise_if(confirmed, storage, flash, product, own)
}

/// As [`raise`], for a program that has no store open. It opens one with only the settings, which
/// prepares them on a new device: up to 12 erases. `pause` runs after each, as in [`RegionFlash`],
/// and nothing outside `settings` can be written.
pub fn raise_in<F: Flash>(
    flash: &mut F,
    settings: Region,
    layout: &auris_boot::Layout,
    running: Slot,
    product: &str,
    own: u32,
    pause: impl FnMut(),
) -> Result<Lowest, Error<RegionError<F::Error>>> {
    let confirmed = auris_boot::is_confirmed(flash, layout, running).map_err(RegionError::Flash)?;
    let places = auris_storage::Layout {
        pairing: None,
        ..auris_storage::Layout::new(settings, layout.sector_size)
    };
    let flash = &mut RegionFlash::new(flash, settings, layout.sector_size, pause);
    let mut storage = Storage::open(flash, &places)?;
    raise_if(confirmed, &mut storage, flash, product, own)
}

/// As [`raise`], for a `flash` that cannot read the slot choice. `confirmed` says whether the program that runs is
/// confirmed.
pub fn raise_if<F: Flash>(
    confirmed: bool,
    storage: &mut Storage,
    flash: &mut F,
    product: &str,
    own: u32,
) -> Result<Lowest, Error<F::Error>> {
    let mut value = [0; 8];
    let (name, number) = value.split_at_mut(4);
    name.copy_from_slice(&Sha256::digest(product)[..4]);
    number.copy_from_slice(&own.to_le_bytes());

    let mut bytes = [0; 8];
    let (stored, damaged) = match storage.get(flash, &KEY, &mut bytes) {
        Ok(Some(&[a, b, c, d, ref number @ ..])) if [a, b, c, d] == value[..4] => {
            (number.try_into().map_or(0, u32::from_le_bytes), false)
        }
        Ok(_) => (0, false),
        // Lost, but a program that is confirmed brings its own.
        Err(Error::Damaged) => (0, true),
        Err(e) => return Err(e),
    };
    let kind = Kind::Setting;
    let lost = damaged || storage.was_damaged(kind) || storage.was_empty(kind);
    if own <= stored || !confirmed {
        return Ok(Lowest {
            epoch: stored,
            lost,
        });
    }
    if damaged {
        storage.clear_owner(flash, kind, OWNER.id)?;
    }
    storage.set(flash, &KEY, &value)?;
    Ok(Lowest { epoch: own, lost })
}
