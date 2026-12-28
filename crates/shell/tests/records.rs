use std::convert::Infallible;

use auris_boot::Flash;
use auris_crash::{Area, Kind, Record, Text};
use auris_shell::latest_before;

struct Ram(Vec<u8>);

impl Flash for Ram {
    type Error = Infallible;

    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), Infallible> {
        buf.copy_from_slice(&self.0[offset as usize..][..buf.len()]);
        Ok(())
    }

    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), Infallible> {
        self.0[offset as usize..][..data.len()].copy_from_slice(data);
        Ok(())
    }

    fn erase_sector(&mut self, offset: u32) -> Result<(), Infallible> {
        self.0[offset as usize..][..4096].fill(0xFF);
        Ok(())
    }
}

#[test]
fn records_come_from_the_newest_to_the_oldest() {
    let area = Area {
        start: 4096,
        sectors: 3,
        sector_size: 4096,
    };
    let mut flash = Ram(vec![0x5A; 5 * 4096]);
    assert_eq!(latest_before(&area, &mut flash, u32::MAX), Ok(None));
    for count in 1..=7 {
        let record = Record::new(Kind::Panic, 5, Text::new("panel"), "broken");
        area.store(&mut flash, record).unwrap();
        let mut before = u32::MAX;
        for newer in 0..4 {
            let record = latest_before(&area, &mut flash, before).unwrap();
            assert_eq!(record, area.nth_latest(&mut flash, newer).unwrap());
            assert_eq!(record.is_some(), newer < count.min(3));
            before = record.map_or(0, |record| record.sequence);
        }
    }
    // A damaged one does not count.
    let newest = area.latest(&mut flash).unwrap().unwrap().sequence;
    let sector = (0..3).find(|s| area.read(&mut flash, *s).unwrap().unwrap().sequence == newest);
    flash.0[4096 * (1 + sector.unwrap() as usize) + 40] ^= 1;
    let record = latest_before(&area, &mut flash, u32::MAX).unwrap().unwrap();
    assert_eq!(record.sequence, newest - 1);
}
