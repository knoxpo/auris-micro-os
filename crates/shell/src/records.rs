//! Crash records, one after the other.

use auris_boot::Flash;
use auris_crash::{Area, RECORD_LEN, Record};

/// The newest record with a lower sequence number than this. While flash is read, it has no record on the
/// stack, and [`Area::nth_latest`] has several. A shell with a small stack could not take that.
///
/// It is here, and not beside the other one, so that a program without a shell stays the same to the byte.
pub fn latest_before<F: Flash>(
    area: &Area,
    flash: &mut F,
    before: u32,
) -> Result<Option<Record>, F::Error> {
    let mut bytes = [0; RECORD_LEN];
    let mut newest = None;
    for sector in 0..area.sectors {
        flash.read(area.start + sector * area.sector_size, &mut bytes)?;
        if let Some(sequence) = sequence(&bytes)
            && sequence < before
            && newest.is_none_or(|(newest, _)| sequence > newest)
        {
            newest = Some((sequence, sector));
        }
    }
    let Some((_, sector)) = newest else {
        return Ok(None);
    };
    flash.read(area.start + sector * area.sector_size, &mut bytes)?;
    Ok(Record::from_bytes(&bytes))
}

/// By itself, so that the record is gone from the stack afterwards.
#[inline(never)]
fn sequence(bytes: &[u8; RECORD_LEN]) -> Option<u32> {
    Record::from_bytes(bytes).map(|record| record.sequence)
}
