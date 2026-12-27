//! The power goes at every single write and erase of each call, also while the next start
//! repairs what the first cut left.

mod sim;

use auris_fs::{Error, Fs, Open};
use sim::{DAMAGES, Rng, Sim, Tree, check_space, tree, write_all};

type Result<T = ()> = core::result::Result<T, Error>;
type Step = fn(&mut Fs, &mut Sim) -> Result;

/// Starts again, and checks that one of these trees is there, and stays there.
fn check(mut disk: Sim, allowed: &[&Tree], what: &str) -> Sim {
    disk.restart();
    let mut fs = Fs::new();
    fs.mount(&mut disk)
        .unwrap_or_else(|e| panic!("{what}: {e:?}"));
    let found = tree(&mut fs, &mut disk).unwrap_or_else(|e| panic!("{what}: {e:?}"));
    assert!(allowed.contains(&&found), "{what}: neither old nor new");
    check_space(&fs, &disk.info, &found);
    // What one start showed, the next one shows too, although some bits still read
    // differently each time.
    for _ in 0..3 {
        fs.mount(&mut disk)
            .unwrap_or_else(|e| panic!("{what}: {e:?} later"));
        assert_eq!(
            tree(&mut fs, &mut disk).unwrap(),
            found,
            "{what}: changed later"
        );
    }
    // It is a normal volume, and the way to go on has no old bits in it.
    fs.append(&mut disk, "after", &[9; 700])
        .unwrap_or_else(|e| panic!("{what}: {e:?} in append"));
    fs.append(&mut disk, "after", &[9; 700])
        .unwrap_or_else(|e| panic!("{what}: {e:?} in append"));
    fs.mount(&mut disk)
        .unwrap_or_else(|e| panic!("{what}: {e:?} after append"));
    let mut later = found.clone();
    later.insert("after".into(), Some(vec![9; 1400]));
    assert_eq!(
        tree(&mut fs, &mut disk).unwrap(),
        later,
        "{what}: damaged later"
    );
    check_space(&fs, &disk.info, &later);
    disk
}

/// Cuts this step everywhere. With `again`, also each start after a cut.
fn cut_everywhere(before: &Sim, step: Step, again: bool, what: &str) -> usize {
    let mut fs = Fs::new();
    let mut disk = before.clone();
    fs.mount(&mut disk).unwrap();
    let old = tree(&mut fs, &mut disk).unwrap();
    step(&mut fs, &mut disk).unwrap_or_else(|e| panic!("{what}: {e:?}"));
    let new = tree(&mut fs, &mut disk).unwrap();

    let mut cuts = 0;
    for damage in DAMAGES {
        for at in 0.. {
            let mut disk = before.clone();
            disk.rng = Rng(at as u64 * 7 + 1);
            let mut fs = Fs::new();
            disk.left = Some((at, damage));
            let result = fs.mount(&mut disk).and_then(|()| step(&mut fs, &mut disk));
            if !disk.is_off {
                assert_eq!(result, Ok(()));
                break;
            }
            // An error may come although the change is there, but not the other way round.
            let allowed: &[&Tree] = if result.is_ok() {
                &[&new]
            } else {
                &[&old, &new]
            };
            cuts += 1;
            let what = format!("{what}, {damage:?} at {at}/{}", disk.operations);
            if again {
                for damage in DAMAGES {
                    for at in 0.. {
                        let mut disk = disk.clone();
                        disk.restart();
                        disk.left = Some((at, damage));
                        // This start may not even notice the cut.
                        let mut fs = Fs::new();
                        let _ = fs
                            .mount(&mut disk)
                            .and_then(|()| fs.put(&mut disk, "x", b""));
                        if !disk.is_off {
                            break;
                        }
                        cuts += 1;
                        let mut with_x: Vec<Tree> = allowed.iter().map(|&t| t.clone()).collect();
                        for tree in &mut with_x {
                            tree.insert("x".into(), Some(vec![]));
                        }
                        let mut all = allowed.to_vec();
                        all.extend(&with_x);
                        check(disk, &all, &format!("{what}, then {damage:?} at {at}"));
                    }
                }
            }
            check(disk, allowed, &what);
        }
    }
    assert!(cuts > 0, "{what} writes nothing");
    cuts
}

const STEPS: [(&str, Step); 16] = [
    ("create", |fs, d| fs.put(d, "new", b"12345")),
    ("create a large one", |fs, d| {
        fs.put(d, "docs/new", &[5; 3000])
    }),
    ("replace", |fs, d| fs.put(d, "small", b"other")),
    ("replace a large one", |fs, d| {
        fs.put(d, "large", &[6; 2500])
    }),
    ("empty a file", |fs, d| fs.put(d, "large", b"")),
    ("append", |fs, d| fs.append(d, "small", b" and more")),
    ("append to a block", |fs, d| {
        fs.append(d, "large", &[7; 600])
    }),
    ("append many units", |fs, d| {
        write_all(fs, d, "docs/half", Open::Append, &[&[8; 100], &[9; 1900]])
    }),
    ("copy", |fs, d| fs.copy(d, "large", None, "docs/copy")),
    ("copy over", |fs, d| fs.copy(d, "small", None, "large")),
    ("rename", |fs, d| fs.rename(d, "large", "larger")),
    ("move over", |fs, d| fs.rename(d, "docs/half", "large")),
    ("move a folder", |fs, d| fs.rename(d, "docs", "empty/docs")),
    ("remove", |fs, d| fs.remove(d, "large")),
    ("remove a folder", |fs, d| fs.remove(d, "empty")),
    ("create a folder", |fs, d| fs.create_dir(d, "docs/more")),
];

/// A volume with some files. `filler` more changes decide how full the log is.
fn prepared(mut disk: Sim, filler: usize) -> Sim {
    let d = &mut disk;
    let mut fs = Fs::new();
    fs.format(d).unwrap();
    fs.create_dir(d, "docs").unwrap();
    fs.create_dir(d, "empty").unwrap();
    fs.put(d, "small", b"small").unwrap();
    fs.put(d, "large", &[1; 2200]).unwrap();
    fs.put(d, "docs/half", &[2; 1000]).unwrap();
    for n in 0..filler {
        fs.put(d, "small", &[n as u8; 30]).unwrap();
    }
    disk
}

#[test]
fn each_call_is_cut_at_each_step() {
    let mut cuts = 0;
    for (what, step) in STEPS {
        for filler in 0..6 {
            let before = prepared(Sim::new(24, 1024), filler);
            cuts += cut_everywhere(&before, step, false, &format!("{what}, filler {filler}"));
        }
    }
    println!("{cuts} cuts");
}

#[test]
fn the_start_after_a_cut_is_cut_too() {
    let mut cuts = 0;
    for (n, (what, step)) in STEPS.into_iter().enumerate() {
        let before = prepared(Sim::new(24, 1024), n % 5);
        cuts += cut_everywhere(&before, step, true, what);
    }
    println!("{cuts} cuts");
}

#[test]
fn a_real_block_size_is_cut_too() {
    for (what, step) in STEPS {
        for filler in [0, 8, 9, 10] {
            let before = prepared(Sim::new(16, 4096), filler);
            cut_everywhere(&before, step, false, &format!("{what}, filler {filler}"));
        }
    }
}

/// A log of several blocks.
#[test]
fn a_volume_with_many_files_is_cut_too() {
    let mut disk = prepared(Sim::new(64, 1024), 0);
    let mut fs = Fs::new();
    fs.mount(&mut disk).unwrap();
    for n in 0..40 {
        let path = format!("docs/a file with a longer name {n}");
        fs.put(&mut disk, &path, &[n; 40]).unwrap();
    }
    for (what, step) in [STEPS[0], STEPS[6], STEPS[11], STEPS[13]] {
        cut_everywhere(&disk, step, false, what);
    }
}

/// A device that keeps writes back until a sync, and then loses any of them.
#[test]
fn a_device_that_changes_the_order_is_cut_too() {
    let units: &[usize] = if cfg!(feature = "large-units") {
        &[256, 512]
    } else {
        &[4, 256]
    };
    for &unit in units {
        for erases in [true, false] {
            for (what, step) in STEPS {
                for seed in 0..4 {
                    let mut disk = Sim::with(24, 2048, unit, erases);
                    disk.reorders = true;
                    if !erases {
                        // Old content of a card.
                        disk.data = Rng(seed).bytes(disk.data.len());
                    }
                    let before = prepared(disk, seed as usize);
                    cut_everywhere(&before, step, false, &format!("{what}, unit {unit}"));
                }
            }
        }
    }
}

/// What was synced stays, whatever comes after it through the same open file.
#[test]
fn an_open_file_keeps_its_last_sync() {
    let part = |n: usize| vec![n as u8 + 1; 150 + n * 90];
    let sizes: Vec<usize> = (0..8)
        .scan(0, |sum, n| {
            *sum += part(n).len();
            Some(*sum)
        })
        .collect();
    let run = |disk: &mut Sim| -> (usize, Result) {
        let mut synced = 0;
        let mut fs = Fs::new();
        let mut work = || -> Result {
            fs.mount(disk)?;
            let mut file = fs.open(disk, "log", Open::Append)?;
            for n in 0..8 {
                fs.write(disk, &mut file, &part(n))?;
                fs.sync(disk, &mut file)?;
                synced += 1;
            }
            fs.close(disk, file)
        };
        let result = work();
        (synced, result)
    };
    let before = prepared(Sim::new(24, 1024), 0);
    let all: Vec<u8> = (0..8).flat_map(part).collect();
    for damage in DAMAGES {
        for at in 0.. {
            let mut disk = before.clone();
            disk.left = Some((at, damage));
            let (synced, result) = run(&mut disk);
            if !disk.is_off {
                assert_eq!(result, Ok(()));
                break;
            }
            disk.restart();
            let mut fs = Fs::new();
            fs.mount(&mut disk).unwrap();
            let mut buf = vec![0; all.len()];
            let length = fs.get(&mut disk, "log", &mut buf);
            let last = if synced == 0 {
                Err(Error::NotFound)
            } else {
                Ok(sizes[synced - 1])
            };
            let next = sizes.get(synced).copied().ok_or(Error::NotFound);
            assert!(
                length == last || length == next,
                "{damage:?} at {at}: {length:?}"
            );
            let length = length.unwrap_or(0);
            assert_eq!(buf[..length], all[..length], "{damage:?} at {at}");
        }
    }
}

/// Also the very first format, on flash where nothing was ever written.
#[test]
fn the_first_format_is_cut() {
    for damage in DAMAGES {
        for at in 0.. {
            let mut disk = Sim::new(16, 1024);
            disk.left = Some((at, damage));
            let mut fs = Fs::new();
            let result = fs.format(&mut disk);
            if !disk.is_off {
                result.unwrap();
                break;
            }
            disk.restart();
            match fs.mount(&mut disk) {
                Ok(()) => {}
                Err(Error::Blank) => fs.format(&mut disk).unwrap(),
                Err(e) => panic!("{damage:?} at {at}: {e:?}"),
            }
            assert!(tree(&mut fs, &mut disk).unwrap().is_empty());
            fs.put(&mut disk, "a", b"1").unwrap();
        }
    }
}
