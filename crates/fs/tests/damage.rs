//! Volumes that went bad, and volumes that somebody made to do harm. Nothing may panic, hang or
//! loop. Damage of something that was safe has to be reported.
//!
//! The checks are calculated here again, only from `docs/storage-format.md`.

mod sim;

use auris_fs::{Disk, DiskError, DiskInfo, Error, Fs, Open};
use sim::{Rng, Sim, Tree, tree};

const UNIT: usize = 256;
const CONTENT: usize = UNIT - 8;

fn crc32(bytes: impl Iterator<Item = u8>) -> u32 {
    let mut crc = !0u32;
    for byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ ((crc & 1) * 0xEDB8_8320);
        }
    }
    !crc
}

/// Gives a unit of a log the right check.
fn seal(unit: &mut [u8], generation: u32, block: usize, number: usize) {
    let place = [
        generation.to_le_bytes(),
        ((block * 4 + number) as u32).to_le_bytes(),
    ];
    let content = unit[..CONTENT].iter().copied();
    let crc = crc32(place.concat().into_iter().chain(content));
    unit[CONTENT..CONTENT + 4].copy_from_slice(&crc.to_le_bytes());
    unit[CONTENT + 4..].fill(0);
}

/// Stops a test that would never end, and forgets the rules of flash: a hostile volume breaks
/// them, and only has to do no harm.
struct Fuse {
    data: Vec<u8>,
    block: usize,
    reads: usize,
}

impl Disk for Fuse {
    fn info(&mut self) -> Result<DiskInfo, DiskError> {
        Ok(DiskInfo {
            size: self.data.len() as u64,
            read_unit: 1,
            write_unit: 4,
            erase_unit: self.block as u32,
            erases: true,
        })
    }
    fn read(&mut self, at: u64, buf: &mut [u8]) -> Result<(), DiskError> {
        self.reads += 1;
        assert!(self.reads < 200_000, "it does not end");
        let from = self.data.get(at as usize..at as usize + buf.len());
        buf.copy_from_slice(from.expect("a read outside"));
        Ok(())
    }
    fn write(&mut self, at: u64, data: &[u8]) -> Result<(), DiskError> {
        let to = self.data.get_mut(at as usize..at as usize + data.len());
        for (to, new) in to.expect("a write outside").iter_mut().zip(data) {
            *to &= new;
        }
        Ok(())
    }
    fn erase(&mut self, at: u64, length: u64) -> Result<(), DiskError> {
        self.data[at as usize..(at + length) as usize].fill(0xFF);
        Ok(())
    }
    fn sync(&mut self) -> Result<(), DiskError> {
        Ok(())
    }
}

/// Uses everything on a volume that nobody can trust.
fn use_all(data: Vec<u8>, block: usize) -> bool {
    let mut disk = Fuse {
        data,
        block,
        reads: 0,
    };
    let d = &mut disk;
    let mut fs = Fs::new();
    let mounted = fs.mount(d).is_ok();
    for path in ["", "docs"] {
        d.reads = 0;
        let Ok(mut list) = fs.list(d, path) else {
            continue;
        };
        while let Ok(Some(entry)) = fs.next_entry(d, &mut list) {
            d.reads = 0;
            let Some(name) = entry.name() else { continue };
            let path = if path.is_empty() {
                name.into()
            } else {
                format!("{path}/{name}")
            };
            let _ = fs.get(d, &path, &mut vec![0; 20_000]);
            if let Ok(mut file) = fs.open(d, &path, Open::Append) {
                let _ = fs.write(d, &mut file, &[1; 300]);
                let _ = fs.close(d, file);
            }
            let _ = fs.rename(d, &path, "moved");
            let _ = fs.remove(d, "moved");
        }
    }
    d.reads = 0;
    let _ = fs.put(d, "large", &[2; 1000]);
    let _ = fs.copy(d, "large", None, "docs/copy");
    let _ = fs.remove(d, "docs");
    let _ = fs.space();
    d.reads = 0;
    let _ = fs.mount(d);
    mounted
}

/// A volume with a log in two parts, so that a base and later changes are in it.
fn good() -> (Sim, Tree) {
    let mut disk = Sim::new(16, 1024);
    let d = &mut disk;
    let mut fs = Fs::new();
    fs.format(d).unwrap();
    fs.create_dir(d, "docs").unwrap();
    fs.put(d, "docs/a", &[1; 1500]).unwrap();
    fs.put(d, "docs/b", b"b").unwrap();
    for name in ["d", "e", "docs/f"] {
        fs.put(d, name, name.repeat(230).as_bytes()).unwrap();
    }
    fs.put(d, "c", &[2; 300]).unwrap();
    fs.mount(d).unwrap();
    // Moves the log. One more change follows.
    fs.put(d, "c", &[3; 600]).unwrap();
    fs.put(d, "last", b"last").unwrap();
    let all = tree(&mut fs, d).unwrap();
    (disk, all)
}

/// Finds the units of the newest log: block, number and generation.
fn log_units(data: &[u8]) -> Vec<(usize, usize, u32)> {
    let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
    let is_head = |b: &usize| data[b * 1024..].starts_with(b"AUFS");
    let first = (0..16)
        .filter(is_head)
        .max_by_key(|b| word(b * 1024 + 8))
        .unwrap();
    let generation = word(first * 1024 + 8);
    let mut units = Vec::new();
    let (mut block, mut unit) = (first, 0);
    loop {
        let at = block * 1024 + unit * UNIT;
        if data[at + CONTENT + 4..at + UNIT] != [0; 4] {
            return units;
        }
        units.push((block, unit, generation));
        unit += 1;
        if unit == 4 {
            unit = 0;
            block = word(at + CONTENT - 3) as usize & 0xFFFF;
            if block == 0xFFFF {
                return units;
            }
        }
    }
}

#[test]
fn each_damaged_byte_is_noticed_or_does_not_matter() {
    let (disk, all) = good();
    let units = log_units(&disk.data);
    let (mut refused, mut in_file, mut unused) = (0, 0, 0);
    for at in 0..disk.data.len() {
        for flip in [0x01, 0x80] {
            let mut disk = disk.clone();
            disk.data[at] ^= flip;
            let (block, unit) = (at / 1024, at % 1024 / UNIT);
            let is_log =
                units.iter().any(|u| (u.0, u.1) == (block, unit)) && at % UNIT < CONTENT + 4;
            let mut fs = Fs::new();
            if let Err(e) = fs.mount_read_only(&mut disk) {
                // Without its first four bytes, nothing says that this is a volume.
                let is_magic = (block, unit) == (units[0].0, 0) && at % UNIT < 4;
                // Bits that are 1 where 0 is right are what a cut leaves, so it still counts.
                let is_lost = disk.data[at] & flip == 0;
                let expected = if is_magic && is_lost {
                    Error::Unknown
                } else {
                    Error::Damaged
                };
                assert_eq!(e, expected, "at {at:#x}");
                assert!(is_log);
                refused += 1;
                continue;
            }
            assert!(!is_log, "damage at {at:#x} was not noticed");
            match tree(&mut fs, &mut disk) {
                Ok(found) => {
                    assert_eq!(found, all, "at {at:#x}");
                    unused += 1;
                }
                Err(e) => {
                    assert_eq!(e, Error::Damaged);
                    in_file += 1;
                }
            }
        }
    }
    println!("log: {refused}, files: {in_file}, no effect: {unused}");
    assert!(refused > 0 && in_file > 0);
}

/// One bad file does not take the others with it, and can be deleted.
#[test]
fn a_damaged_file_can_be_removed() {
    let (mut disk, _) = good();
    let at = disk.data.windows(200).position(|w| w == [1; 200]).unwrap();
    disk.data[at] = 7;
    let mut fs = Fs::new();
    fs.mount(&mut disk).unwrap();
    let mut buf = [0; 2000];
    assert_eq!(fs.get(&mut disk, "docs/a", &mut buf), Err(Error::Damaged));
    assert_eq!(fs.copy(&mut disk, "docs/a", None, "x"), Err(Error::Damaged));
    assert_eq!(fs.get(&mut disk, "c", &mut buf), Ok(600));
    fs.remove(&mut disk, "docs/a").unwrap();
    assert_eq!(tree(&mut fs, &mut disk).unwrap().len(), 7);
}

/// Changes a few bytes of the log, and gives the units the right checks again.
#[test]
fn hostile_logs_do_no_harm() {
    let (disk, _) = good();
    let units = log_units(&disk.data);
    assert!(units.len() >= 3);
    let mut rng = Rng(77);
    let mut mounted = 0;
    let rounds = 20_000;
    for _ in 0..rounds {
        let mut data = disk.data.clone();
        for _ in 0..1 + rng.below(3) {
            let (block, unit, generation) = units[rng.below(units.len())];
            let from = block * 1024 + unit * UNIT;
            let part = &mut data[from..from + UNIT];
            for _ in 0..1 + rng.below(4) {
                // Mostly where something stands.
                let used = part[..CONTENT].iter().rposition(|&b| b != 0).unwrap_or(0) + 1;
                let at = match rng.below(8) {
                    0 => CONTENT - 1 - rng.below(4),
                    _ => rng.below(used),
                };
                part[at] = match rng.below(5) {
                    0 => 0,
                    1 => 0xFF,
                    2 => part[at].wrapping_add(1),
                    3 => part[at] ^ 1 << rng.below(8),
                    _ => rng.below(20) as u8,
                };
            }
            seal(part, generation, block, unit);
        }
        mounted += usize::from(use_all(data, 1024));
    }
    println!("{mounted} of {rounds} could be mounted");
    assert!(mounted > rounds / 20 && mounted < rounds);
}

/// Links that lead back, to the same block or behind the end.
#[test]
fn links_cannot_make_a_circle() {
    let (disk, _) = good();
    let units = log_units(&disk.data);
    let last = units.iter().find(|u| u.1 == 3).expect("a full block");
    for link in 0..20u16 {
        let mut data = disk.data.clone();
        let from = last.0 * 1024 + 3 * UNIT;
        let unit = &mut data[from..from + UNIT];
        unit[CONTENT - 3..CONTENT - 1].copy_from_slice(&link.to_le_bytes());
        for ends in [0, 1] {
            unit[CONTENT - 1] = ends;
            seal(unit, last.2, last.0, 3);
        }
        use_all(data, 1024);
    }
}

#[test]
fn noise_does_no_harm() {
    let (disk, _) = good();
    let mut rng = Rng(5);
    for round in 0..3000 {
        let mut data = if round % 3 == 0 {
            rng.bytes(16384)
        } else {
            disk.data.clone()
        };
        for _ in 0..rng.below(8) {
            let (at, length) = (rng.below(16384), rng.below(1024));
            let end = (at + length).min(16384);
            let from = rng.below(16384 - length);
            match rng.below(3) {
                0 => data[at..end].fill(0xFF),
                1 => data[at..end].fill(0),
                _ => data.copy_within(from..from + (end - at), at),
            }
        }
        use_all(data, 1024);
    }
}

/// Marks of a newer version, in the first unit of the log.
#[test]
fn abilities_of_later_versions() {
    let (disk, all) = good();
    let (block, _, generation) = log_units(&disk.data)[0];
    let with = |at: usize, value: u8| {
        let mut disk = disk.clone();
        let head = &mut disk.data[block * 1024..][..UNIT];
        head[at] = value;
        seal(head, generation, block, 0);
        disk
    };
    let mut fs = Fs::new();
    for (at, value, expected) in [
        (4, 2, Error::Unsupported),
        (20, 1, Error::Unsupported),
        (21, 1, Error::Unsupported),
        (22, 1, Error::Encrypted),
        // A longer head is not a cipher.
        (23, 40, Error::Unsupported),
        (12, 15, Error::OtherSize),
    ] {
        let mut disk = with(at, value);
        let before = disk.data.clone();
        assert_eq!(fs.mount(&mut disk), Err(expected), "byte {at}");
        assert_eq!(disk.data, before);
    }
    // May be read, but not written.
    let mut disk = with(18, 1);
    fs.mount(&mut disk).unwrap();
    assert_eq!(tree(&mut fs, &mut disk).unwrap(), all);
    assert_eq!(fs.remove(&mut disk, "c"), Err(Error::ReadOnly));
    // May be ignored.
    let mut disk = with(16, 1);
    fs.mount(&mut disk).unwrap();
    fs.remove(&mut disk, "c").unwrap();
}

/// The start of a volume, with one unit after the other. The first gets the bit that says so.
fn image(units: &[Vec<u8>]) -> Sim {
    let mut disk = Sim::new(16, 1024);
    let mut head = b"AUFS".to_vec();
    head.extend([1, 8, 10, 1, 1, 0, 0, 0, 16]);
    head.resize(32, 0);
    head[23] = 32;
    for (n, records) in units.iter().enumerate() {
        let part = &mut disk.data[n * UNIT..][..UNIT];
        part.fill(0);
        let from = if n == 0 { 32 } else { 0 };
        part[..from].copy_from_slice(&head[..from]);
        part[from..from + records.len()].copy_from_slice(records);
        if n == 3 {
            // No other block follows.
            part[CONTENT - 3..].fill(0xFF);
        }
        part[CONTENT - 1] = if n == 0 { 3 } else { 1 };
        seal(part, 1, 0, n);
    }
    disk
}

fn record(kind: u8, name: &str, id: u8, parent: u8, tail: &[u8]) -> Vec<u8> {
    let length = (name.len() + tail.len()) as u8;
    let mut record = vec![kind, name.len() as u8, id, 0, parent, 0, length, 0];
    record.extend((tail.len() as u32).to_le_bytes());
    record.extend(name.as_bytes());
    record.extend(tail);
    record
}

/// Records that a later version may add, and this one skips. They change nothing here, whatever
/// number they have.
#[test]
fn records_of_later_versions() {
    let photo = record(1, "photo", 1, 0, b"abc");
    let expected: Tree = [("photo".into(), Some(b"abc".to_vec()))].into();
    for id in [0, 1, 2] {
        for kind in [0x80, 0xFF] {
            let extra = record(kind, "", id, 0, b"note");
            for units in [
                vec![[photo.clone(), extra.clone()].concat()],
                vec![photo.clone(), extra.clone()],
                vec![extra.clone(), photo.clone(), extra.clone(), extra.clone()],
            ] {
                let mut disk = image(&units);
                let mut fs = Fs::new();
                fs.mount(&mut disk).unwrap();
                assert_eq!(tree(&mut fs, &mut disk).unwrap(), expected);
                // Also when the log moves, and after it.
                let mut expected = expected.clone();
                for name in ["a", "b", "c"] {
                    fs.put(&mut disk, name, b"1").unwrap();
                    expected.insert(name.into(), Some(b"1".to_vec()));
                }
                assert_eq!(tree(&mut fs, &mut disk).unwrap(), expected);
                fs.mount(&mut disk).unwrap();
                assert_eq!(tree(&mut fs, &mut disk).unwrap(), expected);
            }
        }
    }
    let mut disk = image(&[record(4, "", 1, 0, b"")]);
    assert_eq!(Fs::new().mount(&mut disk), Err(Error::Unsupported));
}

/// A volume with a cipher, as the format plans it: only the first unit of a log has a check that
/// this version knows.
#[test]
fn an_encrypted_volume_is_named_so() {
    let mut rng = Rng(3);
    let mut disk = image(&[rng.bytes(CONTENT - 33)]);
    disk.data[22..24].copy_from_slice(&[1, 100]);
    seal(&mut disk.data[..UNIT], 1, 0, 0);
    for n in 1..8 {
        let mut unit = rng.bytes(UNIT);
        unit[UNIT - 4..].fill(0);
        disk.data[n * UNIT..][..UNIT].copy_from_slice(&unit);
    }
    let before = disk.data.clone();
    assert_eq!(Fs::new().mount(&mut disk), Err(Error::Encrypted));
    assert_eq!(disk.data, before);
}

/// Numbers of a log that nobody reaches by normal use.
#[test]
fn a_log_with_the_highest_numbers() {
    let (disk, all) = good();
    let units = log_units(&disk.data);
    for (generation, is_good) in [(0xFFFE_FFFF, true), (0xFFFF_0000, false), (u32::MAX, false)] {
        let mut disk = disk.clone();
        for &(block, unit, _) in &units {
            let from = block * 1024 + unit * UNIT;
            let part = &mut disk.data[from..from + UNIT];
            if part.starts_with(b"AUFS") {
                part[8..12].copy_from_slice(&generation.to_le_bytes());
            }
            seal(part, generation, block, unit);
        }
        let mut fs = Fs::new();
        assert_eq!(fs.mount(&mut disk).is_ok(), is_good);
        if is_good {
            assert_eq!(tree(&mut fs, &mut disk).unwrap(), all);
            // The log cannot move any more. That is an error, and harms nothing.
            assert_eq!(fs.put(&mut disk, "c", b"1"), Err(Error::Full));
            fs.mount(&mut disk).unwrap();
            assert_eq!(tree(&mut fs, &mut disk).unwrap(), all);
            // A new format starts to count again.
            let mut disk = disk.clone();
            fs.format(&mut disk).unwrap();
            fs.put(&mut disk, "c", b"1").unwrap();
            fs.mount(&mut disk).unwrap();
            assert_eq!(tree(&mut fs, &mut disk).unwrap().len(), 1);
        }
        use_all(disk.data, 1024);
    }
}

/// What is left of a volume after a mount that failed: nothing, and no way to write.
#[test]
fn a_mount_that_failed() {
    let (mut disk, _) = good();
    let mut fs = Fs::new();
    assert_eq!(fs.space(), 0);
    assert_eq!(fs.size(&mut disk, "c"), Err(Error::NotOpen));
    fs.mount(&mut disk).unwrap();
    let file = fs.open(&mut disk, "c", Open::Append).unwrap();
    let (block, unit, _) = log_units(&disk.data)[1];
    disk.data[block * 1024 + unit * UNIT] ^= 1;
    assert_eq!(fs.mount(&mut disk), Err(Error::Damaged));
    assert!(fs.is_read_only());
    assert_eq!(fs.space(), 0);
    assert_eq!(fs.close(&mut disk, file), Err(Error::NotOpen));
    assert_eq!(fs.size(&mut disk, "c"), Err(Error::NotOpen));
    assert_eq!(fs.put(&mut disk, "c", b"1"), Err(Error::ReadOnly));
}

/// Devices that say strange things about themselves.
#[test]
fn strange_devices() {
    let sizes = [
        0,
        1,
        3,
        4,
        255,
        256,
        300,
        512,
        4096,
        1 << 21,
        1 << 31,
        u32::MAX,
    ];
    for write_unit in sizes {
        for erase_unit in sizes {
            for size in [0, 1, 4096, 65536, 1 << 31, 1 << 40, u64::MAX] {
                let mut disk = Sim::new(8, 512);
                disk.info = DiskInfo {
                    size,
                    read_unit: 1,
                    write_unit,
                    erase_unit,
                    erases: true,
                };
                disk.is_off = true;
                assert!(Fs::new().mount(&mut disk).is_err());
            }
        }
    }
}
