//! What `auris provision` writes into the factory data of a device: its ID, and the record that checks its label code.
//! The tool and the device share this format.
//!
//! | Bytes | |
//! |---|---|
//! | 4 | `AFD1`. Another format gets another name |
//! | 16 | The device ID |
//! | 247 | The record of the label code, for [`crate::CodeRecord`] |
//! | 1 | 0, because flash is read in words |
//! | 4 | CRC-32 of everything before, the lowest byte first |
//!
//! It is there twice, at the start of the first two sectors. So damage to one sector does not take the identity.

use auris_boot::{Flash, Region, crc32};
use zeroize::Zeroize;

use crate::{CODE_RECORD, DeviceId};

/// The length of one copy.
pub const FACTORY_DATA: usize = RECORD_END + 1 + 4;
const NAME: &[u8; 4] = b"AFD1";
const ID_END: usize = NAME.len() + 16;
const RECORD_END: usize = ID_END + CODE_RECORD;
const CHECKED: usize = FACTORY_DATA - 4;

/// One copy for flash. It is as secret as the record.
pub fn factory_data(device: DeviceId, record: &[u8; CODE_RECORD]) -> [u8; FACTORY_DATA] {
    let mut copy = [0; FACTORY_DATA];
    copy[..NAME.len()].copy_from_slice(NAME);
    copy[NAME.len()..ID_END].copy_from_slice(&device.bytes());
    copy[ID_END..RECORD_END].copy_from_slice(record);
    let checksum = crc32(&copy[..CHECKED]);
    copy[CHECKED..].copy_from_slice(&checksum.to_le_bytes());
    copy
}

/// The ID and the record in one copy. `None` if it is damaged, or was never written.
pub fn from_factory_data(copy: &[u8; FACTORY_DATA]) -> Option<(DeviceId, &[u8; CODE_RECORD])> {
    let good = copy.starts_with(NAME) && crc32(&copy[..CHECKED]).to_le_bytes() == copy[CHECKED..];
    let id = copy[NAME.len()..ID_END].try_into().ok()?;
    let record = copy[ID_END..RECORD_END].try_into().ok()?;
    good.then_some((DeviceId::from_random(id)?, record))
}

/// Reads the factory data of this device, and puts the record of its label code into `record`. It takes the second copy
/// if the first is damaged. `None` if both are, or if nobody has used `auris provision` on this device.
pub fn read_factory_data<F: Flash>(
    flash: &mut F,
    region: Region,
    sector_size: u32,
    record: &mut [u8; CODE_RECORD],
) -> Result<Option<DeviceId>, F::Error> {
    let mut copy = [0; FACTORY_DATA];
    let mut read = |at| {
        flash.read(at, &mut copy)?;
        Ok(from_factory_data(&copy).map(|(device, found)| {
            *record = *found;
            device
        }))
    };
    let device = match read(region.start) {
        Ok(None) => read(region.start + sector_size),
        first => first,
    };
    copy.zeroize();
    device
}
