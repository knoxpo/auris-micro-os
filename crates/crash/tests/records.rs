use std::{convert::Infallible, fmt::Write};

use auris_boot::Flash;
use auris_crash::{Area, Kind, RECORD_LEN, Record, StoreError, Text};

/// Flash, and the offset of a sector that keeps nothing.
struct Ram(Vec<u8>, Option<u32>);
impl Flash for Ram {
    type Error = Infallible;
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), Infallible> {
        buf.copy_from_slice(&self.0[offset as usize..][..buf.len()]);
        Ok(())
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), Infallible> {
        if self.1 == Some(offset) {
            return Ok(());
        }
        for (old, new) in self.0[offset as usize..].iter_mut().zip(data) {
            *old &= new;
        }
        Ok(())
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), Infallible> {
        self.0[offset as usize..][..4096].fill(0xFF);
        Ok(())
    }
}

const AREA: Area = Area {
    start: 4096,
    sectors: 3,
    sector_size: 4096,
};

fn record(message: &str) -> Record {
    Record {
        kind: Kind::Panic,
        sequence: 0,
        uptime_us: 1 << 40,
        thread: Text::new("radio"),
        message: Text::new(message),
    }
}

#[test]
fn the_newest_replaces_the_oldest() {
    let mut flash = Ram(vec![0x5A; 5 * 4096], None);
    assert_eq!(AREA.latest(&mut flash), Ok(None));
    for n in 1..=7 {
        AREA.store(&mut flash, record(&format!("crash {n}")))
            .unwrap();
        let latest = AREA.latest(&mut flash).unwrap().unwrap();
        assert_eq!(
            (latest.sequence, latest.message.as_str()),
            (n, format!("crash {n}").as_str())
        );
    }
    let mut kept: Vec<u32> = (0..3)
        .map(|s| AREA.read(&mut flash, s).unwrap().unwrap().sequence)
        .collect();
    kept.sort();
    assert_eq!(kept, [5, 6, 7]);
    assert!(
        flash.0[..4096]
            .iter()
            .chain(&flash.0[4 * 4096..])
            .all(|&b| b == 0x5A)
    );
}

#[test]
fn damage_is_noticed() {
    let bytes = record("x").to_bytes();
    assert_eq!(Record::from_bytes(&bytes), Some(record("x")));
    for i in 0..RECORD_LEN {
        let mut bad = bytes;
        bad[i] ^= 1;
        assert_eq!(Record::from_bytes(&bad), None, "byte {i}");
    }
}

#[test]
fn long_text_is_cut_between_characters() {
    let mut text = Text::<4>::EMPTY;
    assert!(write!(text, "abcé").is_err());
    assert_eq!(text.as_str(), "abc");
    assert_eq!(Text::<8>::from_bytes(b"ok\xFFno").as_str(), "ok");
}

#[test]
fn a_bad_sector_is_skipped() {
    let mut flash = Ram(vec![0xFF; 5 * 4096], Some(2 * 4096));
    for n in 1..=5 {
        AREA.store(&mut flash, record("x")).unwrap();
        assert_eq!(AREA.latest(&mut flash).unwrap().unwrap().sequence, n);
    }
    // With one sector that works, there is no other place for the next record.
    let one = Area { sectors: 1, ..AREA };
    let mut flash = Ram(vec![0xFF; 5 * 4096], Some(4096));
    assert_eq!(one.store(&mut flash, record("x")), Err(StoreError::NotKept));
}
