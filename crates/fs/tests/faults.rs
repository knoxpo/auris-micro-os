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
    for (blocks, block, seeds) in [(16, 4096, 300), (16, 1024, 1500)] {
        for seed in 0..seeds {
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

/// Files whose bytes look like the start of the log that they are in.
#[test]
fn content_that_looks_like_a_log() {
    let (blocks, block) = (48, 1024);
    // The number of the log now, and of the one after it.
    for (length, later) in (236..248).flat_map(|l| [(l, 0), (l, 1)]) {
        // The log starts at another block each time, so that it also goes from the last one to the
        // first one.
        for moves in (0..blocks).step_by(3) {
            let (mut fs, mut disk) = new(blocks, block);
            let mut now = Tree::new();
            for _ in 0..moves {
                fs.mount(&mut disk).unwrap();
                fs.put(&mut disk, "x", b"").unwrap();
                now.insert("x".into(), Some(vec![]));
            }
            for n in 0..60 {
                let head = |at: usize| &disk.data[at * block..][..12];
                let heads = (0..blocks).map(head).filter(|h| h.starts_with(b"AUFS"));
                let number = heads.map(|h| u32::from_le_bytes(h[8..].try_into().unwrap()));
                // Not the content of an earlier file.
                let number = number.filter(|&n| n < 1000).max().unwrap() + later;
                let bytes = [*b"AUFS", *b"AUFS", number.to_le_bytes()].concat();
                let data: Vec<u8> = bytes.into_iter().cycle().take(length).collect();
                let name = format!("f{n}");
                fs.put(&mut disk, &name, &data).unwrap();
                now.insert(name, Some(data));
                // The first start may do the harm, and the second one sees it.
                let mut disk = disk.clone();
                let mut fs = Fs::new();
                let what = format!("{length} bytes, {moves} moves, later {later}, round {n}");
                for _ in 0..2 {
                    fs.mount(&mut disk)
                        .unwrap_or_else(|e| panic!("{what}: {e:?}"));
                }
                if n == 59 {
                    assert!(tree(&mut fs, &mut disk).unwrap() == now, "{what}");
                }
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

/// The disk fails in a call, although all of it arrived. Then the power goes in the next one.
#[test]
fn a_cut_after_a_failed_call() {
    let mut cuts = 0;
    for seed in 0..4000 {
        let mut rng = Rng(seed);
        let (mut fs, mut disk) = new(32, 512);
        let mut states: Vec<Tree> = vec![Tree::new()];
        // A log of several blocks, or a short one.
        for n in 0..rng.below(2) * rng.below(20) {
            fs.put(&mut disk, &format!("{n}"), &[1; 200]).unwrap();
            states[0].insert(format!("{n}"), Some(vec![1; 200]));
        }
        for path in ["a", "b"] {
            let length = rng.below(900);
            let data = rng.bytes(length);
            fs.put(&mut disk, path, &data).unwrap();
            states[0].insert(path.into(), Some(data));
        }
        for path in ["a", "b", "c"] {
            // Later than the first writes, so that most of them hit the log.
            let damage = [Damage::All, DAMAGES[rng.below(DAMAGES.len())]][rng.below(2)];
            let most = [14, 60][rng.below(2)];
            disk.left = Some((rng.below(most), damage));
            let most = [200, 900][rng.below(2)];
            let length = rng.below(most);
            let data = rng.bytes(length);
            let result = fs.put(&mut disk, path, &data);
            let with = |tree: &Tree| {
                let mut tree = tree.clone();
                tree.insert(path.into(), Some(data.clone()));
                tree
            };
            if result.is_ok() {
                // The program goes on from what it saw, or from what the disk had.
                states = states.iter().map(with).collect();
            } else {
                states.extend(states.iter().map(with).collect::<Vec<_>>());
                cuts += usize::from(disk.is_off);
            }
            disk.restart();
        }
        fs = Fs::new();
        fs.mount(&mut disk)
            .unwrap_or_else(|e| panic!("seed {seed}: {e:?}"));
        let found =
            tree(&mut fs, &mut disk).unwrap_or_else(|e| panic!("seed {seed}, files: {e:?}"));
        assert!(states.contains(&found), "seed {seed}");
        check(&mut disk, &found, &format!("seed {seed}"));
    }
    assert!(cuts > 3000, "{cuts}");
}

/// A log that goes on in other blocks all the time, cut everywhere, also on a device that loses
/// any of the writes and erases since the last `sync`.
#[test]
fn a_long_log_is_cut_everywhere() {
    for reorders in [false, true] {
        for seed in 0..4 {
            for at in 0.. {
                let (mut fs, mut disk) = new(12, 512);
                disk.reorders = reorders;
                disk.rng = Rng(seed * 10_000 + at as u64);
                disk.left = Some((at, DAMAGES[at % DAMAGES.len()]));
                let mut old = Tree::new();
                let mut new = old.clone();
                for n in 0..90u8 {
                    let name = format!("{}", n % 9);
                    let data = vec![n; 150];
                    new.insert(name.clone(), Some(data.clone()));
                    if fs.put(&mut disk, &name, &data).is_err() {
                        break;
                    }
                    old = new.clone();
                }
                if !disk.is_off {
                    break;
                }
                disk.restart();
                let mut fs = Fs::new();
                let what = format!("{reorders}, seed {seed}, cut at {at}");
                fs.mount(&mut disk)
                    .unwrap_or_else(|e| panic!("{what}: {e:?}"));
                let found = tree(&mut fs, &mut disk).unwrap();
                assert!(found == old || found == new, "{what}");
            }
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

/// The power goes in a call, and at the next start the driver reports an error for each write from
/// some point on. Then the volume can still be read.
#[test]
fn a_repair_that_fails_leaves_a_volume_to_read() {
    let mut read_only = 0;
    for damage in DAMAGES {
        for at in 0.. {
            let (mut fs, mut disk) = new(16, 1024);
            fs.put(&mut disk, "a", &[1; 1500]).unwrap();
            let old = tree(&mut fs, &mut disk).unwrap();
            let mut with_b = old.clone();
            with_b.insert("b".into(), Some(vec![2; 600]));
            disk.left = Some((at, damage));
            _ = fs.put(&mut disk, "b", &[2; 600]);
            if !disk.is_off {
                break;
            }
            disk.restart();
            for fails in 0.. {
                let what = format!("{damage:?} at {at}, fails at {fails}");
                let mut disk = disk.clone();
                disk.fails = Some(fails);
                let mut fs = Fs::new();
                fs.mount(&mut disk)
                    .unwrap_or_else(|e| panic!("{what}: {e:?}"));
                let is_new = |found: &Tree| found == &old || found == &with_b;
                for _ in 0..4 {
                    let found = tree(&mut fs, &mut disk);
                    assert!(is_new(&found.expect(&what)), "{what}");
                }
                if fs.is_read_only() {
                    read_only += 1;
                    assert_eq!(fs.put(&mut disk, "c", b""), Err(Error::ReadOnly));
                }
                let is_done = disk.fails != Some(0);
                disk.fails = None;
                fs.mount(&mut disk).unwrap();
                assert!(!fs.is_read_only());
                let found = tree(&mut fs, &mut disk).unwrap();
                assert!(is_new(&found), "{what}");
                check(&mut disk, &found, &what);
                if is_done {
                    break;
                }
            }
        }
    }
    assert!(read_only > 10, "{read_only}");
}

/// A bit of an old mark turns, and it cannot be written again. The change counts all the same.
#[test]
fn an_old_mark_that_cannot_be_repaired() {
    let (mut fs, mut disk) = new(16, 1024);
    for n in 0..9 {
        fs.put(&mut disk, &format!("{n}"), &[n; 150]).unwrap();
    }
    let all = tree(&mut fs, &mut disk).unwrap();
    let marks = (0..64).map(|unit| unit * 256 + 252);
    let marks: Vec<usize> = marks
        .filter(|&at| disk.data[at..at + 4] == [0; 4])
        .collect();
    let mut turned = 0;
    for at in marks {
        let mut disk = disk.clone();
        disk.data[at] = 4;
        disk.fails = Some(0);
        fs.mount(&mut disk).unwrap();
        turned += usize::from(fs.is_read_only());
        assert!(tree(&mut fs, &mut disk).unwrap() == all);
    }
    assert!(turned > 5, "{turned}");
}

/// Calls fail in their last `sync`, although all of it arrived. Until the next change is on the
/// disk, a cut brings such a change back. So its blocks, and those of a new log, must not get
/// anything else before. In a volume that is nearly full, the next logs would take them.
#[test]
fn a_failed_change_keeps_its_blocks() {
    let mut cuts = 0;
    for (files, spare) in [(0, 2), (3, 2), (6, 1), (6, 2), (6, 4), (10, 2)] {
        // How full the log is. When it cannot get longer, it moves in the call that fails.
        for changes in [0, 1, 6, 13] {
            let (mut fs, mut before) = new(24, 512);
            for n in 0..files {
                fs.put(&mut before, &format!("{n}"), &[n; 200]).unwrap();
            }
            // Leaves a few blocks for other files.
            let length = fs.space() - spare * 496;
            let data = vec![8; length as usize];
            fs.put(&mut before, "fixed", &data).unwrap();
            let old = tree(&mut fs, &mut before).unwrap();
            // Does the work again, with failures after so many writes in the last calls.
            let run = |failures: &[usize]| {
                let (mut fs, mut disk, mut last) = (Fs::new(), before.clone(), Ok(()));
                fs.mount(&mut disk).unwrap();
                for _ in 0..changes {
                    fs.create_dir(&mut disk, "d").unwrap();
                    fs.remove(&mut disk, "d").unwrap();
                }
                for (n, &writes) in failures.iter().enumerate() {
                    disk.fails = Some(writes);
                    last = fs.put(&mut disk, &format!("a{n}"), &[7; 600]);
                    disk.fails = None;
                }
                (fs, disk, last)
            };
            let mut failures = Vec::new();
            for _ in 0..4 {
                for at in 0.. {
                    let (mut fs, mut disk, _) = run(&failures);
                    disk.rng = Rng(at as u64);
                    disk.left = Some((at / DAMAGES.len(), DAMAGES[at % DAMAGES.len()]));
                    _ = fs.put(&mut disk, "b", &[6; 100]);
                    if !disk.is_off {
                        break;
                    }
                    cuts += 1;
                    disk.restart();
                    let what = format!(
                        "{files} files, {spare} spare, {changes} changes, {failures:?}, cut at {at}"
                    );
                    let mut fs = Fs::new();
                    fs.mount(&mut disk)
                        .unwrap_or_else(|e| panic!("{what}: {e:?}"));
                    let mut found =
                        tree(&mut fs, &mut disk).unwrap_or_else(|e| panic!("{what}: {e:?}"));
                    for (name, data) in [("b", vec![6; 100])]
                        .into_iter()
                        .chain(["a0", "a1", "a2", "a3"].map(|a| (a, vec![7; 600])))
                    {
                        let file = found.remove(name);
                        assert!(file.is_none_or(|f| f.unwrap() == data), "{what}");
                    }
                    assert!(found == old, "{what}");
                }
                let (mut fs, mut disk, _) = run(&failures);
                let operations = disk.operations;
                if fs
                    .put(&mut disk, &format!("a{}", failures.len()), &[7; 600])
                    .is_err()
                {
                    break;
                }
                failures.push(disk.operations - operations);
                // After a move of the log, one more write makes the old one useless.
                if run(&failures).2.is_ok() {
                    *failures.last_mut().unwrap() -= 1;
                    assert!(run(&failures).2.is_err());
                }
            }
        }
    }
    assert!(cuts > 3_000, "{cuts}");
}

/// A program drops an open file without `close`, and mounts the volume again with the same state.
/// What it wrote last is still in the block of the file, and the state must not go on there.
#[test]
fn a_mount_forgets_the_files_of_the_one_before() {
    for unsynced in [0, 100, 300, 900] {
        let (mut fs, mut disk) = new(16, 1024);
        fs.put(&mut disk, "a", &[1; 300]).unwrap();
        let mut file = fs.open(&mut disk, "a", Open::Append).unwrap();
        fs.write(&mut disk, &mut file, &vec![2; unsynced]).unwrap();
        fs.mount(&mut disk).unwrap();
        fs.append(&mut disk, "a", &[3; 700]).unwrap();
        let all = [vec![1; 300], vec![3; 700]].concat();
        let expected = [("a".to_string(), Some(all))].into();
        check(&mut disk, &expected, &format!("{unsynced} bytes"));
    }
}
