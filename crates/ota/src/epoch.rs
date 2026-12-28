//! Keeps the lowest security epoch that a device accepts in its settings.
//!
//! A release that fixes a security problem gets a higher epoch than those before it. Once a device
//! has confirmed it, the device takes no update with a lower one.
//!
//! **This stops accidents, and nobody who has the board in hand.** The number lies in ordinary
//! flash. With a cable, everybody can erase it, or write any old program.

use auris_boot::{Flash, Slot};
use auris_storage::{Error, Key, Kind, Owner, SYSTEM_OWNERS, Storage};

const OWNER: Owner = Owner::new(SYSTEM_OWNERS + 1, 1);
const KEY: Key = Key::setting(OWNER, 1, 4);

/// Returns the lowest epoch that the device accepts, for [`Device::epoch`](crate::Device::epoch).
/// `own` is that of the program that runs. If it is higher than the stored one, and this program is
/// confirmed, it is stored first.
///
/// Call it at each start, and again after `auris_boot::confirm`. If the power goes between the
/// confirmation and this, the next start makes up for it. While the program is on trial, nothing
/// is raised, so the version before stays welcome.
///
/// The store has room of its own for this number, also if the program has filled it. So an error
/// means that flash does not work, or that another Auris wrote the settings.
pub fn raise<F: Flash>(
    storage: &mut Storage,
    flash: &mut F,
    layout: &auris_boot::Layout,
    running: Slot,
    own: u32,
) -> Result<u32, Error<F::Error>> {
    let mut bytes = [0; 4];
    let (stored, damaged) = match storage.get(flash, &KEY, &mut bytes) {
        Ok(Some(_)) => (u32::from_le_bytes(bytes), false),
        Ok(None) => (0, false),
        // Lost, but a program that is confirmed brings its own.
        Err(Error::Damaged) => (0, true),
        Err(e) => return Err(e),
    };
    if own <= stored || !auris_boot::is_confirmed(flash, layout, running)? {
        return Ok(stored);
    }
    if damaged {
        storage.clear_owner(flash, Kind::Setting, OWNER.id)?;
    }
    storage.set(flash, &KEY, &own.to_le_bytes())?;
    Ok(own)
}
