use std::{convert::Infallible, fmt::Write};

use auris_boot::Flash;
use auris_crash::{Area, Kind, RECORD_LEN, Record, StackUse, StoreError, Text};

/// Flash, and the offset of a sector that keeps nothing.
#[derive(Clone)]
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
        address: Some(0x400D_1234),
        build: [1, 2, 3, 4, 5, 6, 7, 8],
        stack: StackUse::new(900, 4096),
        fullest: (Text::new("sensor"), StackUse::new(1000, 1024)),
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
    let latest = |n| AREA.nth_latest(&mut flash.clone(), n).unwrap();
    let in_order = [0, 1, 2].map(|n| latest(n).unwrap().sequence);
    assert_eq!((in_order, latest(3)), ([7, 6, 5], None));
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
fn what_is_not_known_stays_unknown() {
    let short = Record::new(Kind::Watchdog, 0, Text::new("radio"), "no sign of life");
    let long = Record::new(Kind::SelfTest, 7, Text::EMPTY, &"x".repeat(300));
    let zero = Record {
        address: Some(0),
        kind: Kind::Deadline,
        ..short
    };
    for record in [short, long, zero] {
        assert_eq!(Record::from_bytes(&record.to_bytes()), Some(record));
    }
    assert_eq!(StackUse::new(70_000, 100_000).size, u16::MAX);
}

/// Up to version 0.0.0, the message had 160 bytes and nothing followed it.
#[test]
fn records_without_details_stay_readable() {
    let old = |message: &str| {
        let mut bytes = [0; RECORD_LEN];
        bytes[..36].copy_from_slice(&record("").to_bytes()[..36]);
        bytes[36..][..message.len()].copy_from_slice(message.as_bytes());
        let crc = auris_boot::crc32(&bytes[..196]);
        bytes[196..].copy_from_slice(&crc.to_le_bytes());
        Record::from_bytes(&bytes).unwrap()
    };
    for (message, rest) in [("on purpose", ""), (&*"y".repeat(120), "\x03\x03\x03")] {
        let expected = Record::new(Kind::Panic, 1 << 40, Text::new("radio"), message);
        assert_eq!(old(&(message.to_owned() + rest)), expected);
    }
}

/// What a version that knows no details does with a record that has them.
#[test]
fn an_older_version_reads_the_message() {
    for message in ["on purpose", &"z".repeat(120)] {
        let bytes = record(message).to_bytes();
        assert_eq!(Text::<160>::from_bytes(&bytes[36..196]).as_str(), message);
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
