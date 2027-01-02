//! Parts of disks, and flash as a disk: nothing outside of a volume is ever written.

#[path = "../../boot/tests/sim/mod.rs"]
mod flash;
mod sim;

use auris_boot::Region;
use auris_chip_esp32::layout::{ALL, MICRO};
use auris_fs::{Disk, DiskError, DiskInfo, Error, FlashDisk, Fs, RamDisk, Volume};
use sim::{DAMAGES, Rng, Sim, tree};

const SECTOR: u32 = flash::SECTOR as u32;

/// Notes what arrives, and holds nothing. So it can be as large as the numbers allow.
struct Notes {
    info: DiskInfo,
    calls: Vec<(&'static str, u64, u64)>,
}

impl Notes {
    fn new(size: u64, read_unit: u32, write_unit: u32, erase_unit: u32) -> Self {
        Self {
            info: DiskInfo {
                size,
                read_unit,
                write_unit,
                erase_unit,
                erases: true,
            },
            calls: Vec::new(),
        }
    }
}

impl Disk for Notes {
    fn info(&mut self) -> Result<DiskInfo, DiskError> {
        Ok(self.info)
    }
    fn read(&mut self, at: u64, buf: &mut [u8]) -> Result<(), DiskError> {
        self.calls.push(("read", at, buf.len() as u64));
        Ok(())
    }
    fn write(&mut self, at: u64, data: &[u8]) -> Result<(), DiskError> {
        self.calls.push(("write", at, data.len() as u64));
        Ok(())
    }
    fn erase(&mut self, at: u64, length: u64) -> Result<(), DiskError> {
        self.calls.push(("erase", at, length));
        Ok(())
    }
    fn sync(&mut self) -> Result<(), DiskError> {
        self.calls.push(("sync", 0, 0));
        Ok(())
    }
}

/// Numbers around each border, and those where a sum of 32 or 64 bits starts again from 0.
fn odd_numbers(start: u64, size: u64) -> Vec<u64> {
    let borders = [
        0,
        size / 2,
        size,
        start,
        start.wrapping_add(size),
        start.wrapping_neg(),
        size.wrapping_neg(),
        1 << 32,
        (1 << 32) - start % (1 << 32),
        1 << 63,
    ];
    let mut all = Vec::new();
    for border in borders {
        for step in [0, 1, 2, 4, 256, 4096] {
            all.extend([border.wrapping_add(step), border.wrapping_sub(step)]);
        }
    }
    all.sort_unstable();
    all.dedup();
    all
}

/// Compares each answer with one that is worked out with numbers that cannot overflow.
#[test]
fn a_volume_passes_on_only_what_is_inside_and_fits() {
    let huge = u64::MAX - 4095;
    for (disk_size, start, size) in [
        (1 << 20, 8192, 16384),
        (1 << 20, 0, 1 << 20),
        (1 << 20, 1 << 20, 0),
        (huge, huge - 8192, 8192),
        (huge, 4096, huge - 4096),
        (huge, 1 << 32, 1 << 32),
    ] {
        let mut disk = Notes::new(disk_size, 2, 4, 4096);
        let mut volume = Volume::new(&mut disk, start, size).unwrap();
        assert_eq!(volume.info().unwrap().size, size);
        let numbers = odd_numbers(start, size);
        let mut expected = Vec::new();
        let (mut data, mut inside) = (vec![0; 1 << 15], 0);
        for &at in &numbers {
            for &length in &numbers {
                for (name, unit) in [("read", 2), ("write", 4), ("erase", 4096)] {
                    // A slice cannot be that long.
                    if name != "erase" && length > data.len() as u64 {
                        continue;
                    }
                    let answer = if u128::from(at) + u128::from(length) > u128::from(size) {
                        Err(DiskError::Outside)
                    } else if at % unit != 0 || length % unit != 0 {
                        Err(DiskError::Misaligned)
                    } else {
                        inside += 1;
                        expected.push((name, start + at, length));
                        Ok(())
                    };
                    let got = match name {
                        "read" => volume.read(at, &mut data[..length as usize]),
                        "write" => volume.write(at, &data[..length as usize]),
                        _ => volume.erase(at, length),
                    };
                    assert_eq!(got, answer, "{name} {at:#x} {length:#x} of {size:#x}");
                }
            }
        }
        assert!(inside > 0);
        volume.sync().unwrap();
        expected.push(("sync", 0, 0));
        assert_eq!(disk.calls, expected);
    }
}

#[test]
fn a_volume_is_whole_blocks_of_its_disk() {
    let huge = u64::MAX - 4095;
    for (disk_size, start, size, error) in [
        (1 << 20, 0, (1 << 20) + 4096, DiskError::Outside),
        (1 << 20, 4096, 1 << 20, DiskError::Outside),
        (1 << 20, (1 << 20) + 4096, 0, DiskError::Outside),
        // The sum of both is small again.
        (1 << 20, u64::MAX - 4095, 8192, DiskError::Outside),
        (huge, 4096, u64::MAX - 4095, DiskError::Outside),
        (1 << 20, 256, 4096, DiskError::Misaligned),
        (1 << 20, 4096, 256, DiskError::Misaligned),
    ] {
        let volume = Volume::new(Notes::new(disk_size, 1, 4, 4096), start, size);
        assert_eq!(volume.err(), Some(error), "{start:#x} {size:#x}");
    }
    // The largest unit counts, whichever it is. One of 0 is a fault of the driver.
    for units in [(4096, 1, 1), (1, 4096, 1), (1, 1, 4096), (0, 4, 512)] {
        let disk = Notes::new(1 << 20, units.0, units.1, units.2);
        let volume = Volume::new(disk, 512, 4096);
        assert_eq!(volume.err(), Some(DiskError::Misaligned));
    }
}

#[test]
fn a_volume_in_a_volume_stays_in_both() {
    let mut disk = Notes::new(1 << 20, 4, 4, 512);
    let outer = Volume::new(&mut disk, 4096, 8192).unwrap();
    let mut inner = Volume::new(outer, 1024, 2048).unwrap();
    inner.write(2044, &[0; 4]).unwrap();
    assert_eq!(inner.write(2048, &[0; 4]), Err(DiskError::Outside));
    let outer = Volume::new(&mut disk, 4096, 8192).unwrap();
    assert!(Volume::new(outer, 1024, 8192).is_err());
    assert_eq!(disk.calls, [("write", 4096 + 1024 + 2044, 4)]);
}

/// Everything that an application does with files and with positions. It does not know what kind of
/// disk it has.
fn application(disk: &mut dyn Disk) -> Result<sim::Tree, Error> {
    let block = u64::from(disk.info()?.erase_unit);
    disk.erase(0, 2 * block)?;
    disk.write(block - 4, b"raw DATA")?;
    let mut back = [0; 12];
    disk.read(block - 8, &mut back)?;
    assert_eq!(&back, b"\xFF\xFF\xFF\xFFraw DATA");
    assert_eq!(disk.write(block, b"data"), Err(DiskError::NotKept));
    assert_eq!(disk.read(1, &mut back), Err(DiskError::Misaligned));
    disk.erase(0, 2 * block)?;

    let mut fs = Fs::new();
    // Data behind an erased start is no first `format` that was cut.
    disk.write(4, b"data")?;
    assert_eq!(fs.mount(disk), Err(Error::Unknown));
    disk.erase(0, block)?;
    assert_eq!(fs.mount(disk), Err(Error::Blank));
    fs.format(disk)?;
    fs.create_dir(disk, "docs")?;
    for n in 0..40 {
        fs.append(disk, "docs/log", &[n; 100])?;
    }
    fs.copy(disk, "docs/log", None, "copy")?;
    fs.rename(disk, "docs/log", "docs/old")?;
    fs.put(disk, "docs/log", b"new")?;
    fs.put(disk, "gone", &[7; 2000])?;
    fs.remove(disk, "gone")?;
    fs.mount(disk)?;
    let mut all = sim::Tree::new();
    all.extend(tree(&mut fs, disk)?);
    Ok(all)
}

#[test]
fn an_application_does_the_same_in_ram_and_in_flash() {
    let mut memory = vec![0x5A; 40 * RamDisk::BLOCK];
    let mut ram = RamDisk::new(&mut memory);
    let start = 4 * RamDisk::BLOCK as u64;
    let mut volume = Volume::new(&mut ram, start, 32 * RamDisk::BLOCK as u64).unwrap();
    let in_ram = application(&mut volume).unwrap();
    assert_eq!(in_ram.len(), 4);

    let mut sim = flash::Sim::new(64 * flash::SECTOR);
    let region = Region::new(8 * SECTOR, 60 * SECTOR);
    let mut disk = FlashDisk::new(&mut sim, region, SECTOR, || ());
    let mut volume = Volume::new(&mut disk, 4 * 4096, 32 * 4096).unwrap();
    assert_eq!(application(&mut volume).unwrap(), in_ram);
}

/// The disk for volumes in each layout, with flash that is full of other things.
#[test]
fn no_volume_reaches_a_part_of_the_system() {
    // `volumes` of the port makes a disk of this one region, and only where there is one. Nothing stops a
    // program yet that calls `FlashDisk::new` with another region.
    assert_eq!(ALL.iter().filter(|l| l.volumes.is_some()).count(), 1);
    let region = MICRO.volumes.unwrap();
    let mut sim = flash::Sim::new(MICRO.visible as usize);
    let mut rng = Rng(3);
    sim.data.fill_with(|| rng.next() as u8);
    let from = region.start as usize;
    // Blank, so that the application may use it.
    sim.data[from..].fill(0xFF);
    let before = sim.data.clone();

    let mut disk = FlashDisk::new(&mut sim, region, SECTOR, || ());
    let size = u64::from(region.size());
    for start in odd_numbers(region.start.into(), size) {
        // Raw, without a volume. These positions would be the start of a part of the system if a sum
        // had only 32 bits.
        let is_inside = start < size;
        if !is_inside {
            assert!(disk.write(start, &[0; 4]).is_err());
            assert!(disk.erase(start, 4096).is_err());
        }
        for length in odd_numbers(region.start.into(), size) {
            match Volume::new(&mut disk, start, length) {
                Ok(_) => assert!(start % 4096 == 0 && start + length <= size),
                Err(_) => assert!(
                    start % 4096 != 0
                        || length % 4096 != 0
                        || u128::from(start) + u128::from(length) > size.into()
                ),
            }
        }
    }
    // Everything that a program can do with the largest and with a small volume.
    application(&mut Volume::new(&mut disk, 0, size).unwrap()).unwrap();
    assert!(sim.data[..from] == before[..from]);

    // Now with neighbours that are not blank.
    let (start, length) = (0x3_0000, 0x4_0000);
    let volume = from + start..from + start + length;
    sim.data.fill_with(|| rng.next() as u8);
    sim.data[volume.clone()].fill(0xFF);
    let before = sim.data.clone();
    let mut disk = FlashDisk::new(&mut sim, region, SECTOR, || ());
    let (start, length) = (start as u64, length as u64);
    application(&mut Volume::new(&mut disk, start, length).unwrap()).unwrap();
    assert!(sim.data[..volume.start] == before[..volume.start]);
    assert!(sim.data[volume.end..] == before[volume.end..]);
    assert!(sim.data[volume.clone()] != before[volume]);
}

/// The power goes at each write and erase, in every way. The neighbours never change, and the files
/// are whole after the next start.
#[test]
fn a_cut_volume_leaves_its_neighbours_alone() {
    const BLOCK: usize = 512;
    let (start, size) = (4 * BLOCK as u64, 16 * BLOCK as u64);
    let work = |fs: &mut Fs, disk: &mut dyn Disk| -> Result<(), Error> {
        fs.mount(disk)?;
        fs.put(disk, "a", &[2; 1500])?;
        fs.append(disk, "log", &[3; 300])?;
        fs.rename(disk, "a", "b")?;
        fs.remove(disk, "log")
    };
    let mut disk = Sim::new(24, BLOCK);
    let mut rng = Rng(9);
    disk.data.fill_with(|| rng.next() as u8);
    let mut fs = Fs::new();
    {
        let mut volume = Volume::new(&mut disk, start, size).unwrap();
        fs.format(&mut volume).unwrap();
        fs.put(&mut volume, "b", &[1; 700]).unwrap();
        fs.put(&mut volume, "log", &[1; 700]).unwrap();
    }
    let outside = |disk: &Sim| {
        let end = (start + size) as usize;
        [&disk.data[..start as usize], &disk.data[end..]].concat()
    };
    let before = outside(&disk);
    let steps = {
        let mut all = disk.clone();
        work(&mut fs, &mut Volume::new(&mut all, start, size).unwrap()).unwrap();
        assert!(outside(&all) == before);
        all.operations - disk.operations
    };
    assert!(steps > 40);
    for step in 0..steps {
        for damage in DAMAGES {
            let mut cut = disk.clone();
            cut.left = Some((step, damage));
            let mut volume = Volume::new(&mut cut, start, size).unwrap();
            assert!(work(&mut fs, &mut volume).is_err());
            cut.restart();
            let mut volume = Volume::new(&mut cut, start, size).unwrap();
            fs.mount(&mut volume).unwrap();
            for (name, content) in tree(&mut fs, &mut volume).unwrap() {
                let content = content.unwrap();
                let is_whole = match &*name {
                    "a" => content == [2; 1500],
                    "b" => content == [1; 700] || content == [2; 1500],
                    _ => {
                        content == [[1; 700].as_slice(), &[3; 300]].concat() || content == [1; 700]
                    }
                };
                assert!(is_whole, "{name} at step {step}, {damage:?}");
            }
            assert!(outside(&cut) == before, "at step {step}, {damage:?}");
        }
    }
}

/// What the disk for flash asks of the flash, and what it says about it.
#[test]
fn flash_is_a_disk() {
    let mut sim = flash::Sim::new(16 * flash::SECTOR);
    let mut pauses = 0;
    let region = Region::new(2 * SECTOR, 10 * SECTOR);
    let mut disk = FlashDisk::new(&mut sim, region, SECTOR, || pauses += 1);
    let info = disk.info().unwrap();
    assert_eq!((info.size, info.erase_unit), (8 * 4096, 4096));
    assert_eq!((info.read_unit, info.write_unit, info.erases), (4, 4, true));

    disk.erase(4096, 2 * 4096).unwrap();
    disk.write(4096, &[1; 4092]).unwrap();
    disk.write(2 * 4096 - 4, &[2; 8]).unwrap();
    let mut back = [0; 12];
    disk.read(2 * 4096 - 8, &mut back).unwrap();
    assert_eq!(back, [1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2]);
    // Not erased before.
    assert_eq!(disk.write(4096, &[2; 4]), Err(DiskError::NotKept));
    for (at, length, error) in [
        (8 * 4096, 4096, DiskError::Outside),
        (7 * 4096, 8192, DiskError::Outside),
        ((1 << 32) - 2 * 4096, 4096, DiskError::Outside),
        (4096, 1 << 32, DiskError::Outside),
        (4, 4096, DiskError::Misaligned),
        (4096, 4, DiskError::Misaligned),
    ] {
        assert_eq!(disk.erase(at, length), Err(error));
    }
    let mut buf = [0; 8];
    assert_eq!(disk.read(8 * 4096 - 4, &mut buf), Err(DiskError::Outside));
    assert_eq!(disk.write(8 * 4096 - 4, &buf), Err(DiskError::Outside));
    assert_eq!(disk.read(2, &mut buf), Err(DiskError::Misaligned));
    assert_eq!(disk.write(0, &buf[..2]), Err(DiskError::Misaligned));
    // Nothing is no work, also at the very end.
    disk.erase(8 * 4096, 0).unwrap();
    disk.write(8 * 4096, &[]).unwrap();
    // Two erases, one sector that was filled, and a read past `READ_BEFORE_PAUSE`.
    assert_eq!(pauses, 4);

    use flash::Op::{Erase, Program};
    let (first, second) = (3 * SECTOR, 4 * SECTOR);
    let done = [
        Erase(first),
        Erase(second),
        Program(first),
        Program(second - 4),
        Program(second),
        Program(first),
    ];
    assert_eq!(sim.log, done);

    // A sector size of 0 is a fault of the driver. It must not end in a division by it.
    let mut disk = FlashDisk::new(&mut sim, region, 0, || ());
    assert_eq!(disk.erase(0, 0), Err(DiskError::Misaligned));

    for damage in flash::DAMAGE {
        sim.left = Some((0, damage));
        let mut disk = FlashDisk::new(&mut sim, region, SECTOR, || ());
        assert_eq!(disk.write(0, &[0; 4]), Err(DiskError::Failed));
    }
}
