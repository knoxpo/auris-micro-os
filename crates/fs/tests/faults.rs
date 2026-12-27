//! Faults that are rare, and content that is made to look like something else. Each of these did
//! harm once.

mod sim;

use auris_fs::{Error, Fs, Open};
use sim::{DAMAGES, Damage, Rng, Sim, Tree, check_space, tree};

fn new(blocks: usize, block: usize) -> (Fs, Sim) {
    let mut disk = Sim::new(blocks, block);
    let mut fs = Fs::new();
    fs.format(&mut disk).unwrap();
    (fs, disk)
}

/// Starts again a few times, and compares everything.
fn check(disk: &mut Sim, expected: &Tree, what: &str) {
    for n in 0..4 {
        let mut fs = Fs::new();
        fs.mount(disk)
            .unwrap_or_else(|e| panic!("{what}, start {n}: {e:?}"));
        let found = tree(&mut fs, disk).unwrap_or_else(|e| panic!("{what}, start {n}: {e:?}"));
        assert!(found == *expected, "{what}, start {n}: not the same");
        check_space(&fs, &disk.info, &found);
    }
}

/// A cut leaves a unit that reads as good only now and then. Whatever a start makes of it, work
/// that was finished after that start must stay.
#[test]
fn work_after_a_cut_stays() {
    for (blocks, block) in [(16, 4096), (16, 1024)] {
        for seed in 0..600 {
            let mut rng = Rng(seed);
            let (mut fs, mut disk) = new(blocks, block);
            disk.rng = Rng(!seed);
            let change = |rng: &mut Rng, fs: &mut Fs, disk: &mut Sim, tree: Option<&mut Tree>| {
                let path = ["work", "big", "cfg", "other"][rng.below(4)];
                let length = [20, 200, 3000][rng.below(3)];
                let data = rng.bytes(length);
                let result = fs.put(disk, path, &data);
                match result {
                    Ok(()) => _ = tree.map(|t| t.insert(path.into(), Some(data))),
                    Err(e) => assert!(e == Error::Full || tree.is_none(), "{e:?}"),
                }
            };
            for _ in 0..rng.below(20) {
                change(&mut rng, &mut fs, &mut disk, None);
            }
            // Mostly the fault that is hardest to see.
            let damage = [Damage::OneBit, DAMAGES[rng.below(DAMAGES.len())]][rng.below(2)];
            disk.left = Some((rng.below(60), damage));
            for _ in 0..200 {
                if !disk.is_off {
                    change(&mut rng, &mut fs, &mut disk, None);
                }
            }
            disk.restart();
            let what = format!("blocks of {block}, seed {seed}");
            fs.mount(&mut disk)
                .unwrap_or_else(|e| panic!("{what}: {e:?}"));
            let mut now = tree(&mut fs, &mut disk).unwrap();
            for _ in 0..4 {
                change(&mut rng, &mut fs, &mut disk, Some(&mut now));
            }
            check(&mut disk, &now, &what);
        }
    }
}

/// Files whose bytes look like the start of a log, at each place and with each likely number.
#[test]
fn content_that_looks_like_a_log() {
    for (block, lengths) in [(4096, 200..216), (1024, 232..248)] {
        for length in lengths {
            for number in 2..6u32 {
                let (mut fs, mut disk) = new(32, block);
                let mut now = Tree::new();
                let bytes = [*b"AUFS", *b"AUFS", number.to_le_bytes()].concat();
                let data: Vec<u8> = bytes.into_iter().cycle().take(length).collect();
                let what = format!("blocks of {block}, {length} bytes, number {number}");
                for n in 0..60 {
                    let name = format!("f{n}");
                    fs.put(&mut disk, &name, &data).unwrap();
                    now.insert(name, Some(data.clone()));
                    // The first start may do the harm, and the second one sees it.
                    let mut disk = disk.clone();
                    let mut fs = Fs::new();
                    for _ in 0..2 {
                        fs.mount(&mut disk)
                            .unwrap_or_else(|e| panic!("{what}, {n} files: {e:?}"));
                    }
                }
                check(&mut disk, &now, &what);
            }
        }
    }
}

/// The driver says that it erased a block, but some of it is as it was.
#[test]
fn an_erase_that_did_nothing() {
    for bad in 0..16 {
        for kept in [256, 512, 1024] {
            let (mut fs, mut disk) = new(16, 1024);
            disk.lazy = [(bad, kept)].into();
            let mut rng = Rng(bad as u64);
            for n in 0..300 {
                let length = [30, 100, 700][n % 3] + rng.below(200);
                let data = rng.bytes(length);
                let what = format!("block {bad} keeps {kept}, round {n}");
                let path = ["a", "b"][n % 2];
                fs.put(&mut disk, path, &data).unwrap();
                fs.mount(&mut disk)
                    .unwrap_or_else(|e| panic!("{what}: {e:?}"));
                let mut buf = [0; 1000];
                let length = fs.get(&mut disk, path, &mut buf).expect(&what);
                assert_eq!(buf[..length], data, "{what}");
            }
        }
    }
}

/// Files are mixed up easily with several volumes in one program. Nothing may be harmed.
#[test]
fn a_file_belongs_to_its_volume() {
    for length in [100, 5000] {
        let ((mut a, mut disk_a), (mut b, mut disk_b)) = (new(64, 1024), new(64, 1024));
        b.put(&mut disk_b, "precious", &[9; 6000]).unwrap();
        let before = tree(&mut b, &mut disk_b).unwrap();
        // The same number in the same place is open on both.
        let own = b.open(&mut disk_b, "precious", Open::Append).unwrap();
        let mut file = a.open(&mut disk_a, "x", Open::Append).unwrap();
        a.write(&mut disk_a, &mut file, &vec![1; length]).unwrap();
        let wrong = b.write(&mut disk_b, &mut file, &[2; 500]);
        assert_eq!(wrong, Err(Error::NotOpen));
        assert_eq!(b.sync(&mut disk_b, &mut file), Err(Error::NotOpen));
        assert_eq!(b.close(&mut disk_b, file), Err(Error::NotOpen));
        b.close(&mut disk_b, own).unwrap();
        check(&mut disk_b, &before, "another volume");
    }
}

/// The volume is full in the middle of a move of the log. What was written of the new log must
/// not count later.
#[test]
fn full_while_the_log_moves() {
    for (blocks, block) in [(8, 512), (8, 1024), (12, 512)] {
        let mut failed = 0;
        for seed in 0..30 {
            let mut rng = Rng(seed);
            let (mut fs, mut disk) = new(blocks, block);
            let mut now = Tree::new();
            for n in 0..300 {
                // Nearly all of it lies in the log.
                let name = format!("{}", rng.below(60));
                let length = rng.below(248);
                let data = rng.bytes(length);
                let result = if rng.below(4) == 0 && now.contains_key(&name) {
                    now.remove(&name);
                    fs.remove(&mut disk, &name)
                } else {
                    let result = fs.put(&mut disk, &name, &data);
                    if result.is_ok() {
                        now.insert(name, Some(data));
                    }
                    result
                };
                if result.is_ok() {
                    continue;
                }
                assert_eq!(result, Err(Error::Full));
                failed += 1;
                let mut disk = disk.clone();
                for _ in 0..2 {
                    let mut fs = Fs::new();
                    let what = format!("{blocks} blocks of {block}, seed {seed}, round {n}");
                    fs.mount(&mut disk)
                        .unwrap_or_else(|e| panic!("{what}: {e:?}"));
                    assert!(tree(&mut fs, &mut disk).unwrap() == now, "{what}");
                }
            }
        }
        assert!(failed > 200, "{failed}");
    }
}

/// The disk fails for a moment, and the program goes on without a new start.
#[test]
fn work_after_a_failed_call_stays() {
    for seed in 0..1500 {
        let mut rng = Rng(seed);
        let (mut fs, mut disk) = new(16, 1024);
        let mut now = Tree::new();
        let mut open = Vec::new();
        for (n, path) in ["a", "b", "c"].into_iter().enumerate() {
            let length = rng.below(2500);
            now.insert(path.into(), Some(rng.bytes(length)));
            fs.put(&mut disk, path, now[path].as_ref().unwrap())
                .unwrap();
            if n < 2 {
                open.push(fs.open(&mut disk, path, Open::Append).unwrap());
            }
        }
        disk.left = Some((rng.below(25), DAMAGES[rng.below(DAMAGES.len())]));
        for file in &mut open {
            _ = fs.write(&mut disk, file, &[7; 1500]);
        }
        let mut open = open.into_iter();
        let (a, b) = (open.next().unwrap(), open.next().unwrap());
        // Some end with an error, and some without the wish to keep anything.
        if rng.below(2) == 0 {
            _ = fs.close(&mut disk, a);
        } else {
            _ = fs.discard(&mut disk, a);
        }
        _ = fs.close(&mut disk, b);
        disk.restart();
        for _ in 0..rng.below(8) {
            let path = ["c", "d", "e"][rng.below(3)];
            let length = rng.below(1500);
            let data = rng.bytes(length);
            let mut all = now.get(path).cloned().flatten().unwrap_or_default();
            all.extend(&data);
            match fs.append(&mut disk, path, &data) {
                Ok(()) => _ = now.insert(path.into(), Some(all)),
                Err(e) => assert_eq!(e, Error::Full, "seed {seed}"),
            }
        }
        let what = format!("seed {seed}");
        let mut found = tree(&mut fs, &mut disk).unwrap_or_else(|e| panic!("{what}: {e:?}"));
        for path in ["a", "b"] {
            // With all of it, or as it was.
            let mut all = now[path].clone().unwrap();
            let is = found.remove(path).unwrap();
            if is != now[path] {
                all.extend(&[7; 1500]);
                assert!(is == Some(all), "{what}: {path}");
                now.insert(path.into(), is.clone());
            }
            found.insert(path.into(), is);
        }
        assert!(found == now, "{what}");
        if fs.put(&mut disk, "last", b"").is_ok() {
            now.insert("last".into(), Some(vec![]));
            check(&mut disk, &now, &what);
        }
    }
}

/// What was written and then dropped is not a part of the file, also when more is added.
#[test]
fn dropped_units_do_not_come_back() {
    for length in (0..2300).step_by(50) {
        for dropped in [100, 300, 900] {
            let (mut fs, mut disk) = new(16, 1024);
            fs.put(&mut disk, "a", &vec![1; length]).unwrap();
            fs.append(&mut disk, "a", &[2; 260]).unwrap();
            let mut file = fs.open(&mut disk, "a", Open::Append).unwrap();
            fs.write(&mut disk, &mut file, &vec![3; dropped]).unwrap();
            fs.discard(&mut disk, file).unwrap();
            fs.append(&mut disk, "a", &[4; 600]).unwrap();
            let all = [vec![1; length], vec![2; 260], vec![4; 600]].concat();
            let expected = [("a".to_string(), Some(all))].into();
            check(&mut disk, &expected, &format!("{length} and {dropped}"));
        }
    }
}
