//! Files that get a little more after each start, as records of a device do. Each start begins a
//! new block, so without care such a file soon lies in too many pieces.

mod sim;

use auris_fs::{Error, Fs, Open};
use sim::{DAMAGES, Rng, Sim, Tree, check_space, tree, with_seeds};

/// The content of file `n`. Each part of it is different.
fn content(n: usize, from: usize, length: usize) -> Vec<u8> {
    let byte = |at: usize| (at * 31 + (at >> 8) * 7 + n) as u8;
    (from..from + length).map(byte).collect()
}

/// Each start adds to one of the files in turn, until one does not fit. Returns how much of the
/// volume was free then, in thousandths.
fn grow(blocks: usize, block: usize, files: usize, step: impl Fn(&mut Rng) -> usize) -> usize {
    let mut disk = Sim::new(blocks, block);
    let mut fs = Fs::new();
    fs.format(&mut disk).unwrap();
    let room = fs.space() as usize;
    let mut rng = Rng(files as u64);
    let mut sizes = vec![0; files];
    let mut starts = 0;
    let (mut most, mut before) = (0, 0);
    loop {
        fs.mount(&mut disk).unwrap();
        let n = starts % files;
        let data = content(n, sizes[n], step(&mut rng));
        match fs.append(&mut disk, &format!("{n}"), &data) {
            Ok(()) => sizes[n] += data.len(),
            Err(Error::Full) => break,
            Err(e) => panic!("{e:?}"),
        }
        starts += 1;
        let erases = disk.erases.iter().sum::<u32>();
        most = most.max(erases - before);
        before = erases;
    }
    let left = fs.space() as usize * 1000 / room;
    // Otherwise a start could take very long.
    assert!(most <= 30, "{most} erases for one start");
    println!(
        "{blocks} of {block}, {files} files: {starts} starts, {} bytes, {left} of 1000 free, \
         {before} erases, at most {most} for a start, and {} of a block",
        sizes.iter().sum::<usize>(),
        disk.erases.iter().max().unwrap()
    );
    let worn = *disk.erases.iter().max().unwrap() as usize;
    assert!(worn <= 8 * before as usize / blocks, "{:?}", disk.erases);
    fs.mount(&mut disk).unwrap();
    let all = tree(&mut fs, &mut disk).unwrap();
    for (n, &size) in sizes.iter().enumerate() {
        assert!(all[&format!("{n}")] == Some(content(n, 0, size)));
    }
    left
}

#[test]
fn growth_over_many_starts_fills_the_volume() {
    let mut worst = grow(512, 4096, 1, |_| 300);
    for files in [1, 2, 3, 7] {
        worst = worst.max(grow(512, 4096, files, |_| 5000));
        worst = worst.max(grow(512, 4096, files, |_| 9000));
        worst = worst.max(grow(512, 4096, files, |rng| 1 + rng.below(12_000)));
        worst = worst.max(grow(512, 512, files, |_| 700));
        worst = worst.max(grow(512, 512, files, |rng| 1 + rng.below(1500)));
        worst = worst.max(grow(128, 4096, files, |_| 5000));
    }
    assert!(worst <= 10, "{worst} of 1000 were free");
}

/// A volume where each start added to one of these files, just before the start that had the most
/// work. Returns also which file that adds to.
fn grown(blocks: usize, files: usize) -> (Sim, Tree, usize) {
    let mut disk = Sim::new(blocks, 512);
    let mut fs = Fs::new();
    fs.format(&mut disk).unwrap();
    let mut all = Tree::new();
    let mut most = 0;
    let mut found = None;
    for n in (0..files).cycle() {
        let before = (disk.clone(), all.clone(), n);
        let name = format!("{n}");
        let file = all.entry(name.clone()).or_default();
        let file = file.get_or_insert_default();
        let data = content(n, file.len(), 700);
        fs.mount(&mut disk).unwrap();
        if fs.append(&mut disk, &name, &data).is_err() {
            break;
        }
        file.extend(data);
        let operations = disk.operations - before.0.operations;
        if operations > most {
            (most, found) = (operations, Some(before));
        }
    }
    println!("{blocks} blocks, {files} files: {most} writes and erases for one start");
    found.unwrap()
}

/// The power goes at each step of a call that brings pieces together, and at the next start.
#[test]
fn bringing_pieces_together_is_cut_everywhere() {
    for (blocks, files) in [(80, 1), (200, 1), (200, 2), (200, 3)] {
        let (before, old, n) = grown(blocks, files);
        let name = format!("{n}");
        let mut new = old.clone();
        let file = new.get_mut(&name).unwrap().as_mut().unwrap();
        let data = content(n, file.len(), 700);
        file.extend(&data);
        for damage in DAMAGES {
            for at in 0.. {
                let what = format!("{blocks}, {files}, {damage:?} at {at}");
                let mut disk = before.clone();
                disk.rng = Rng(at as u64);
                disk.reorders = at % 3 == 2;
                let mut fs = Fs::new();
                fs.mount(&mut disk).unwrap();
                disk.left = Some((at, damage));
                let result = fs.append(&mut disk, &name, &data);
                if !disk.is_off {
                    assert_eq!(result, Ok(()));
                    // So pieces were really brought together.
                    assert!(at > 30, "{at}");
                    break;
                }
                // The next start goes on with it, and is cut as well.
                disk.restart();
                disk.left = Some((at / 2, DAMAGES[at % DAMAGES.len()]));
                _ = fs.mount(&mut disk);
                _ = fs.append(&mut disk, &name, b"");
                disk.restart();
                for _ in 0..3 {
                    fs.mount(&mut disk)
                        .unwrap_or_else(|e| panic!("{what}: {e:?}"));
                    let found = tree(&mut fs, &mut disk).expect(&what);
                    assert!(found == old || result.is_ok() || found == new, "{what}");
                    check_space(&fs, &disk.info, &found);
                }
                // The way to go on has nothing old in it.
                let mut now = tree(&mut fs, &mut disk).unwrap();
                let file = now.get_mut(&name).unwrap().as_mut().unwrap();
                let data = content(n, file.len(), 900);
                match fs.append(&mut disk, &name, &data) {
                    Ok(()) => file.extend(&data),
                    Err(e) => assert_eq!(e, Error::Full, "{what}"),
                }
                fs.mount(&mut disk).unwrap();
                assert!(tree(&mut fs, &mut disk).unwrap() == now, "{what}");
                check_space(&fs, &disk.info, &now);
            }
        }
    }
}

/// Hundreds of starts, many of them cut, on good disks and on worn ones, until the volume is
/// full.
#[test]
fn growth_with_cuts_fills_the_volume_too() {
    with_seeds(|more| {
        for seed in more..more + 12 {
            let mut rng = Rng(seed);
            let files = 1 + seed as usize % 4;
            let (blocks, block) = [(200, 512), (120, 1024), (90, 4096)][seed as usize % 3];
            let mut disk = Sim::new(blocks, block);
            // Not with worn blocks: there, a read before the `sync` shows what never arrives.
            disk.reorders = seed % 4 == 0;
            if seed % 2 == 1 {
                disk.worn = (0..5).map(|_| rng.below(blocks)).collect();
                disk.refuses = [rng.below(blocks)].into();
            }
            let mut fs = Fs::new();
            fs.format(&mut disk).unwrap();
            let room = fs.space() as usize;
            let mut sizes = vec![0; files];
            let (mut starts, mut cuts) = (0, 0);
            loop {
                let what = format!("seed {seed}, start {starts}");
                fs.mount(&mut disk)
                    .unwrap_or_else(|e| panic!("{what}: {e:?}"));
                starts += 1;
                let n = rng.below(files);
                let data = content(n, sizes[n], 1 + rng.below(block * 5 / 2));
                let name = format!("{n}");
                if rng.below(2) == 0 {
                    disk.left = Some((rng.below(60), DAMAGES[rng.below(DAMAGES.len())]));
                }
                let result = fs.append(&mut disk, &name, &data);
                if disk.is_off {
                    cuts += 1;
                    disk.restart();
                    fs.mount(&mut disk)
                        .unwrap_or_else(|e| panic!("{what}: {e:?}"));
                    let size = fs.size(&mut disk, &name).unwrap_or(0) as usize;
                    assert!(size == sizes[n] || size == sizes[n] + data.len(), "{what}");
                    sizes[n] = size;
                } else {
                    disk.left = None;
                    match result {
                        Ok(()) => sizes[n] += data.len(),
                        Err(Error::Full) => break,
                        Err(e) => panic!("{what}: {e:?}"),
                    }
                }
            }
            fs.mount(&mut disk).unwrap();
            let all = tree(&mut fs, &mut disk).unwrap();
            for (n, &size) in sizes.iter().enumerate().filter(|(_, s)| **s > 0) {
                assert!(all[&format!("{n}")] == Some(content(n, 0, size)));
            }
            let left = fs.space() as usize * 1000 / room;
            println!("seed {seed}: {starts} starts, {cuts} cuts, {left} of 1000 free");
            // Bad blocks take more room than the volume knows of, and make more holes.
            let most = if disk.worn.is_empty() { 50 } else { 200 };
            assert!(left < most && starts > 50 && cuts > 5);
        }
    });
}

/// The same without a new start: other changes always take the block behind the file.
#[test]
fn a_file_that_stays_open_fills_the_volume() {
    let mut disk = Sim::new(256, 512);
    let mut fs = Fs::new();
    fs.format(&mut disk).unwrap();
    let room = fs.space();
    let mut file = fs.open(&mut disk, "log", Open::Append).unwrap();
    let mut size = 0;
    let end = loop {
        let result = fs
            .write(&mut disk, &mut file, &content(0, size, 500))
            .and_then(|()| fs.sync(&mut disk, &mut file));
        if let Err(e) = result {
            break e;
        }
        size += 500;
        if let Err(e) = fs.put(&mut disk, "state", &[size as u8; 400]) {
            break e;
        }
    };
    assert_eq!(end, Error::Full);
    println!("{} of {room} left", fs.space());
    assert!(fs.space() <= room / 50);
    fs.mount(&mut disk).unwrap();
    let mut buf = vec![0; size];
    assert_eq!(fs.get(&mut disk, "log", &mut buf), Ok(size));
    assert!(buf == content(0, 0, size));
}

/// Each start ends with something that was not synced. It stays in the last block of the file, so
/// a later start must not go on in that block, also not after it brought pieces together.
#[test]
fn what_was_not_synced_is_in_nobodys_way() {
    for files in 1..4 {
        let mut disk = Sim::new(150, 2048);
        let mut fs = Fs::new();
        fs.format(&mut disk).unwrap();
        let mut rng = Rng(files as u64);
        let mut sizes = vec![0; files];
        for n in (0..files).cycle() {
            fs.mount(&mut disk).unwrap();
            let data = content(n, sizes[n], 1 + rng.below(5000));
            let name = format!("{n}");
            let mut file = fs.open(&mut disk, &name, Open::Append).unwrap();
            let result = fs
                .write(&mut disk, &mut file, &data)
                .and_then(|()| fs.sync(&mut disk, &mut file));
            if result.is_err() {
                assert_eq!(result, Err(Error::Full));
                break;
            }
            sizes[n] += data.len();
            _ = fs.write(&mut disk, &mut file, &vec![9; rng.below(1500)]);
        }
        fs.mount(&mut disk).unwrap();
        for (n, &size) in sizes.iter().enumerate() {
            let mut buf = vec![0; size];
            assert_eq!(fs.get(&mut disk, &format!("{n}"), &mut buf), Ok(size));
            assert!(buf == content(n, 0, size));
        }
    }
}

/// A damaged unit in the middle of a file is not copied. But something can still be added, and no
/// room is lost.
#[test]
fn a_damaged_file_can_still_grow() {
    let (disk, _, _) = grown(200, 1);
    let (mut added, mut refused) = (0, 0);
    for block in 0..200 {
        let mut disk = disk.clone();
        disk.data[block * 512 + 9] ^= 1;
        let mut fs = Fs::new();
        if fs.mount(&mut disk).is_err() {
            // This was the log.
            continue;
        }
        match fs.append(&mut disk, "0", &[1; 300]) {
            Ok(()) => added += 1,
            // The last block has to be copied.
            Err(e) => {
                assert_eq!(e, Error::Damaged);
                refused += 1;
            }
        }
        let size = fs.size(&mut disk, "0").unwrap() as usize;
        let all = [("0".to_string(), Some(vec![0; size]))].into();
        check_space(&fs, &disk.info, &all);
    }
    assert!(added > 150 && refused <= 1, "{added} and {refused}");
}

/// One block is worn out, and lies where a piece of the file could go. Another place has to do.
#[test]
fn growth_goes_around_a_worn_block() {
    for bad in 0..120 {
        let mut disk = Sim::new(120, 512);
        disk.worn = [bad].into();
        let mut fs = Fs::new();
        fs.format(&mut disk).unwrap();
        for n in 0..65 {
            fs.mount(&mut disk).unwrap();
            fs.append(&mut disk, "a", &content(0, n * 700, 700))
                .unwrap_or_else(|e| panic!("block {bad}, start {n}: {e:?}"));
        }
        let mut buf = vec![0; 65 * 700];
        assert_eq!(fs.get(&mut disk, "a", &mut buf), Ok(buf.len()));
        assert!(buf == content(0, 0, buf.len()));
    }
}

/// What is not synced stays unknown to the disk, also when pieces could be brought together.
#[test]
fn an_unfinished_file_is_not_brought_together() {
    let (blocks, block) = (100, 1024);
    let mut disk = Sim::new(blocks, block);
    let mut fs = Fs::new();
    fs.format(&mut disk).unwrap();
    fs.put(&mut disk, "a", b"old").unwrap();
    let mut files = 0;
    while fs.put(&mut disk, &format!("{files}"), &[1; 992]).is_ok() {
        files += 1;
    }
    for n in (0..files).step_by(2) {
        fs.remove(&mut disk, &format!("{n}")).unwrap();
    }
    let mut file = fs.open(&mut disk, "a", Open::Replace).unwrap();
    fs.write(&mut disk, &mut file, &[2; 36 * 992]).unwrap();
    // Now there is room behind the pieces.
    for n in (1..files).step_by(2) {
        fs.remove(&mut disk, &format!("{n}")).unwrap();
    }
    fs.write(&mut disk, &mut file, &[2; 100]).unwrap();
    assert_eq!(fs.size(&mut disk, "a"), Ok(3));
    fs.discard(&mut disk, file).unwrap();
    assert_eq!(fs.get(&mut disk, "a", &mut [0; 3]), Ok(3));
}
