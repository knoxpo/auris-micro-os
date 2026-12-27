//! Many random calls, compared with a simple picture of the files. In between, the power goes,
//! blocks wear out and the volume is mounted again. The numbers are the same in each run.

mod sim;

use auris_fs::{Error, Fs, Open};
use sim::{DAMAGES, Rng, Sim, Tree, check_space, tree};

const PATHS: [&str; 12] = [
    "a",
    "b",
    "log",
    "d",
    "e",
    "d/a",
    "d/b",
    "d/f",
    "e/a",
    "d/f/a",
    "d/f/b",
    "e/long name.txt",
];

fn is_folder(tree: &Tree, path: &str) -> bool {
    tree.get(path).is_some_and(Option::is_none)
}

/// Whether the folder of this path is there.
fn has_parent(tree: &Tree, path: &str) -> bool {
    path.rsplit_once('/')
        .is_none_or(|(p, _)| is_folder(tree, p))
}

/// Does one random call on the volume and on the picture. Returns what the picture says.
fn change(rng: &mut Rng, fs: &mut Fs, disk: &mut Sim, old: &Tree) -> (Tree, Result<(), Error>) {
    let mut new = old.clone();
    let path = PATHS[rng.below(PATHS.len())];
    let to = PATHS[rng.below(PATHS.len())];
    let length = match rng.below(6) {
        0 => 0,
        1..=3 => rng.below(200),
        4 => rng.below(1000),
        _ => rng.below(5000),
    };
    let data = rng.bytes(length);
    let is_file = old.get(path).is_some_and(Option::is_some);
    let good = has_parent(old, path) && !is_folder(old, path);
    let good_to = has_parent(old, to) && !is_folder(old, to);
    let (expected, result) = match rng.below(12) {
        0..=2 => {
            new.insert(path.into(), Some(data.clone()));
            (good, fs.put(disk, path, &data))
        }
        3..=5 => {
            let mut all = old.get(path).cloned().flatten().unwrap_or_default();
            all.extend(&data);
            new.insert(path.into(), Some(all));
            // In pieces, which must not matter.
            let mut work = || {
                let mut file = fs.open(disk, path, Open::Append)?;
                for part in data.chunks(1 + length / 3) {
                    fs.write(disk, &mut file, part)?;
                }
                fs.close(disk, file)
            };
            (good, work())
        }
        6 => {
            new.insert(path.into(), None);
            let good = has_parent(old, path) && !old.contains_key(path);
            (good, fs.create_dir(disk, path))
        }
        7 | 8 => {
            new.remove(path);
            let inside = format!("{path}/");
            let good = old.contains_key(path) && !old.keys().any(|k| k.starts_with(&inside));
            (good, fs.remove(disk, path))
        }
        9 => {
            if let Some(content) = old.get(path) {
                new.insert(to.into(), content.clone());
            }
            (
                is_file && good_to && path != to,
                fs.copy(disk, path, None, to),
            )
        }
        _ => {
            let inside = format!("{path}/");
            let good = if is_file {
                good_to
            } else {
                old.contains_key(path)
                    && has_parent(old, to)
                    && (path == to || !old.contains_key(to) && !to.starts_with(&inside))
            };
            let moved: Vec<String> = old
                .keys()
                .filter(|k| *k == path || k.starts_with(&inside))
                .cloned()
                .collect();
            for from in &moved {
                new.remove(from);
            }
            for from in moved {
                new.insert(from.replacen(path, to, 1), old[&from].clone());
            }
            (good, fs.rename(disk, path, to))
        }
    };
    match result {
        Ok(()) => assert!(expected, "a call worked that should not"),
        Err(e) if e == Error::Full || e.is_disk() => {}
        Err(e) => assert!(!expected, "{e:?}"),
    }
    if result == Ok(()) || expected && result.is_err_and(Error::is_disk) {
        (new, result)
    } else {
        (old.clone(), result)
    }
}

struct Outcome {
    changes: usize,
    cuts: usize,
    full: usize,
}

fn run(mut disk: Sim, seed: u64, rounds: usize) -> Outcome {
    let mut rng = Rng(seed);
    let mut fs = Fs::new();
    fs.format(&mut disk).unwrap();
    let mut now = Tree::new();
    // The blocks of a call that failed come back at the next start.
    let mut has_all_room = disk.worn.is_empty();
    let mut done = Outcome {
        changes: 0,
        cuts: 0,
        full: 0,
    };
    for round in 0..rounds {
        let is_cut = rng.below(8) == 0;
        if is_cut {
            disk.left = Some((rng.below(12), DAMAGES[rng.below(DAMAGES.len())]));
        }
        let (new, result) = change(&mut rng, &mut fs, &mut disk, &now);
        match result {
            Ok(()) => done.changes += 1,
            Err(Error::Full) => done.full += 1,
            _ => {}
        }
        if !disk.is_off {
            disk.left = None;
            now = new;
            if rng.below(20) == 0 {
                fs.mount(&mut disk).unwrap();
                has_all_room = disk.worn.is_empty();
            }
            if rng.below(4) == 0 {
                let found = tree(&mut fs, &mut disk).unwrap();
                assert_eq!(found, now, "seed {seed}, round {round}");
                if has_all_room {
                    check_space(&fs, &disk.info, &now);
                }
            }
            continue;
        }
        done.cuts += 1;
        // Sometimes the device comes back while the program still runs. Its next change that
        // works decides.
        if rng.below(4) == 0 {
            disk.restart();
            has_all_room = false;
            let found = tree(&mut fs, &mut disk).unwrap();
            assert!(found == now || found == new, "seed {seed}, round {round}");
            now = found;
            let result = fs.put(&mut disk, "back", b"");
            if result.is_ok() {
                now.insert("back".into(), Some(vec![]));
                let mut disk = disk.clone();
                let mut fs = Fs::new();
                fs.mount(&mut disk).unwrap();
                let found = tree(&mut fs, &mut disk).unwrap();
                assert_eq!(found, now, "seed {seed}, round {round}: back");
                continue;
            }
            assert!(
                result == Err(Error::Full) || !disk.worn.is_empty(),
                "{result:?}"
            );
        }
        // Sometimes the next starts are cut as well.
        loop {
            disk.restart();
            if rng.below(3) == 0 {
                disk.left = Some((rng.below(3), DAMAGES[rng.below(DAMAGES.len())]));
            }
            fs = Fs::new();
            let mounted = fs.mount(&mut disk);
            if !disk.is_off {
                mounted.unwrap_or_else(|e| panic!("seed {seed}, round {round}: {e:?}"));
                break;
            }
        }
        disk.left = None;
        has_all_room = disk.worn.is_empty();
        let found = tree(&mut fs, &mut disk).unwrap();
        assert!(
            found == now || found == new,
            "seed {seed}, round {round}: a mix"
        );
        now = found;
        if has_all_room {
            check_space(&fs, &disk.info, &now);
        }
    }
    done
}

const ROUNDS: usize = 4000;

/// Does the work with this many different seeds. `AURIS_FS_SEEDS` makes the test longer.
fn with_seeds(f: impl Fn(u64)) {
    let count = std::env::var("AURIS_FS_SEEDS").map_or(1, |n| n.parse().unwrap());
    (0..count).for_each(|n| f(n * 1000));
}

#[test]
fn random_calls_on_flash() {
    with_seeds(|more| {
        for (seed, blocks, block) in [
            (1, 8, 512),
            (2, 16, 1024),
            (3, 40, 1024),
            (4, 16, 4096),
            (5, 64, 512),
        ] {
            let done = run(Sim::new(blocks, block), seed + more, ROUNDS);
            println!(
                "{blocks} blocks of {block}: {} changes, {} cuts, {} times full",
                done.changes, done.cuts, done.full
            );
            assert!(done.changes > ROUNDS / 8 && done.cuts > ROUNDS / 200);
        }
    });
}

#[test]
fn random_calls_on_a_device_that_changes_the_order() {
    let unit = if cfg!(feature = "large-units") {
        512
    } else {
        256
    };
    with_seeds(|more| {
        for (seed, unit, erases) in [(11, unit, false), (12, 4, true), (13, 256, false)] {
            let mut disk = Sim::with(24, 2048, unit, erases);
            disk.reorders = true;
            run(disk, seed + more, ROUNDS);
        }
    });
}

/// Blocks that lose a bit of each write, and blocks that cannot be erased. The driver notices
/// all of it, or not.
#[test]
fn random_calls_with_worn_blocks() {
    with_seeds(|more| {
        for (seed, blocks, block) in [(20, 40, 1024), (21, 16, 512), (22, 13, 4096)] {
            let mut disk = Sim::new(blocks, block);
            disk.worn = [3, 4, 9, 17, 18].into();
            disk.refuses = [6, 25].into();
            disk.lazy = [(7, 256), (10, 4096)].into();
            disk.verifies = more % 2000 == 0;
            run(disk, seed + more, ROUNDS);
        }
    });
}
