//! Disks that are full, worn out or gone, and how evenly blocks are used.

mod sim;

use auris_fs::{Error, Fs, Open};
use sim::{Damage, Rng, Sim, check_space, tree};

fn new(blocks: usize, block: usize) -> (Fs, Sim) {
    let mut disk = Sim::new(blocks, block);
    let mut fs = Fs::new();
    fs.format(&mut disk).unwrap();
    (fs, disk)
}

#[test]
fn the_free_room_can_really_be_used() {
    for (blocks, block) in [(8, 512), (8, 4096), (16, 4096), (64, 4096)] {
        let (mut fs, mut disk) = new(blocks, block);
        let room = fs.space() as usize;
        println!(
            "{blocks} blocks of {block}: {room} of {} bytes",
            blocks * block
        );
        let data = Rng(1).bytes(room);
        fs.put(&mut disk, "all", &data).unwrap();
        assert_eq!(fs.space(), 0);
        let mut buf = vec![0; room];
        assert_eq!(fs.get(&mut disk, "all", &mut buf), Ok(room));
        assert_eq!(buf, data);
        // One unit more does not fit, and leaves everything as it was.
        let more = [0; 300];
        assert_eq!(fs.put(&mut disk, "more", &more), Err(Error::Full));
        assert_eq!(fs.append(&mut disk, "all", &more), Err(Error::Full));
        assert_eq!(tree(&mut fs, &mut disk).unwrap().len(), 1);
        fs.remove(&mut disk, "all").unwrap();
        assert_eq!(fs.space() as usize, room);
    }
}

#[test]
fn a_full_volume_can_always_delete() {
    for (blocks, block, length) in [
        (8, 512, 10),
        (8, 512, 300),
        (16, 1024, 100),
        (64, 1024, 700),
        (16, 4096, 240),
    ] {
        let (mut fs, mut disk) = new(blocks, block);
        let mut names = Vec::new();
        // Until nothing at all can be created.
        for length in [length, 200, 0] {
            for n in 0.. {
                let name = format!("{length} {n}");
                match fs.put(&mut disk, &name, &vec![7; length]) {
                    Ok(()) => names.push(name),
                    Err(Error::Full) => break,
                    Err(e) => panic!("{e:?}"),
                }
            }
        }
        println!("{blocks} blocks of {block}: {} files", names.len());
        let all = tree(&mut fs, &mut disk).unwrap();
        assert_eq!(all.len(), names.len());
        // Also right after a start.
        fs.mount(&mut disk).unwrap();
        for (n, name) in names.iter().enumerate() {
            fs.remove(&mut disk, name)
                .unwrap_or_else(|e| panic!("{n} of {}: {e:?}", names.len()));
        }
        assert!(tree(&mut fs, &mut disk).unwrap().is_empty());
        fs.put(&mut disk, "again", &[1; 100]).unwrap();
        let all = tree(&mut fs, &mut disk).unwrap();
        check_space(&fs, &disk.info, &all);
    }
}

/// A file can only have 32 pieces. If a volume has more holes than that, a large file does not
/// fit, and must not take the room with it.
#[test]
fn a_file_in_too_many_pieces() {
    let (mut fs, mut disk) = new(100, 1024);
    let mut files = 0;
    while fs.put(&mut disk, &format!("{files}"), &[1; 992]).is_ok() {
        files += 1;
    }
    for n in (0..files).step_by(2) {
        fs.remove(&mut disk, &format!("{n}")).unwrap();
    }
    let room = fs.space();
    let all = tree(&mut fs, &mut disk).unwrap();
    for _ in 0..3 {
        let result = fs.put(&mut disk, "large", &vec![1; room as usize]);
        assert_eq!(result, Err(Error::Full));
        assert_eq!(fs.space(), room);
    }
    assert_eq!(tree(&mut fs, &mut disk).unwrap(), all);
    fs.put(&mut disk, "large", &vec![1; 25_000]).unwrap();
}

/// Adds short lines until the volume is full, as a program that records something would.
#[test]
fn a_file_that_grows_slowly_fills_the_volume() {
    for (blocks, block) in [(16, 4096), (64, 4096)] {
        let (mut fs, mut disk) = new(blocks, block);
        let room = fs.space() as usize;
        let mut length = 0;
        let end = loop {
            match fs.append(&mut disk, "log", &[b'x'; 40]) {
                Ok(()) => length += 40,
                Err(e) => break e,
            }
        };
        assert_eq!(end, Error::Full);
        let erases: u32 = disk.erases.iter().sum();
        println!(
            "{blocks} blocks: {length} of {room} bytes, {} syncs, {erases} erases, {} left",
            length / 40,
            fs.space()
        );
        assert_eq!(fs.size(&mut disk, "log"), Ok(length as u32));
        assert!(length > room * 9 / 10);
    }
}

#[test]
fn worn_blocks_are_left_out() {
    for bad in 0..16 {
        let mut disk = Sim::new(16, 1024);
        disk.worn = [bad].into();
        let mut fs = Fs::new();
        fs.format(&mut disk).unwrap();
        let mut rng = Rng(bad as u64);
        for n in 0..30 {
            let data = rng.bytes(3000);
            let path = if n % 2 == 0 { "a" } else { "b" };
            fs.put(&mut disk, path, &data).unwrap();
            fs.append(&mut disk, path, b"more").unwrap();
            let mut buf = [0; 3004];
            fs.get(&mut disk, path, &mut buf).unwrap();
            assert_eq!(buf[..3000], data);
        }
    }
}

#[test]
fn a_disk_where_nothing_works_any_more_can_be_read() {
    let (mut fs, mut disk) = new(16, 1024);
    fs.put(&mut disk, "a", &[3; 2000]).unwrap();
    disk.worn = (0..16).collect();
    disk.refuses = (0..16).collect();
    assert!(fs.put(&mut disk, "b", &[4; 2000]).is_err());
    assert_eq!(fs.size(&mut disk, "a"), Ok(2000));
    fs.mount(&mut disk).unwrap();
    assert_eq!(fs.get(&mut disk, "a", &mut [0; 2000]), Ok(2000));
}

/// The device goes away in the middle of each step, and comes back.
#[test]
fn a_disk_can_disappear() {
    for at in 0..40 {
        let (mut fs, mut disk) = new(16, 1024);
        fs.put(&mut disk, "a", &[3; 2000]).unwrap();
        disk.left = Some((at, Damage::Nothing));
        let mut file = fs.open(&mut disk, "a", Open::Append).unwrap();
        let mut result = Ok(());
        for _ in 0..20 {
            result = result.and_then(|()| fs.write(&mut disk, &mut file, &[4; 200]));
        }
        let closed = fs.close(&mut disk, file);
        if disk.is_off {
            assert!(result == Err(Error::DiskGone) || closed.is_err());
            assert!(fs.size(&mut disk, "none").is_err());
            assert!(fs.put(&mut disk, "b", b"1").is_err());
        }
        // It is back, without a new start. Then the state still fits, or says that it does not.
        disk.restart();
        let size = fs.size(&mut disk, "a").unwrap();
        assert!(size == 2000 || size == 6000);
        fs.put(&mut disk, "b", &[5; 1500]).unwrap();
        fs.mount(&mut disk).unwrap();
        let all = tree(&mut fs, &mut disk).unwrap();
        assert_eq!(all["b"], Some(vec![5; 1500]));
        assert_eq!(all["a"].as_ref().unwrap().len(), size as usize);
        check_space(&fs, &disk.info, &all);
    }
}

#[test]
fn wear_is_spread_over_the_free_part() {
    let (mut fs, mut disk) = new(16, 4096);
    fs.put(&mut disk, "fixed", &[1; 16000]).unwrap();
    disk.erases.fill(0);
    let syncs = 20_000;
    for n in 0..syncs {
        fs.put(&mut disk, "state", &[n as u8; 20]).unwrap();
    }
    let most = *disk.erases.iter().max().unwrap();
    let sum: u32 = disk.erases.iter().sum();
    println!("{syncs} syncs of 20 bytes: {sum} erases, {:?}", disk.erases);
    // 11 blocks are free for the log.
    assert!(most <= sum / 11 * 3 / 2);
}

/// The same for the blocks of files.
#[test]
fn wear_of_files_is_spread_too() {
    let (mut fs, mut disk) = new(16, 1024);
    for n in 0..5000 {
        fs.put(&mut disk, "state", &[n as u8; 900]).unwrap();
    }
    let most = *disk.erases.iter().max().unwrap();
    let sum: u32 = disk.erases.iter().sum();
    println!("{sum} erases, {:?}", disk.erases);
    assert!(most <= sum / 16 * 3 / 2);
}

/// Flash that can only be written in larger pieces has no place for the marks, without which a
/// cut cannot be repaired.
#[test]
fn flash_with_large_write_units_is_refused() {
    let mut disk = Sim::with(16, 2048, 256, true);
    assert_eq!(Fs::new().format(&mut disk), Err(Error::Unsupported));
    assert_eq!(Fs::new().mount(&mut disk), Err(Error::Unsupported));
}
