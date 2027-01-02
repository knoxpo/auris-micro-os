//! What each call does when nothing goes wrong.

mod sim;

use auris_fs::{Disk, DiskError, Error, Fs, MAX_NAME, Open, RamDisk};
use sim::{Rng, Sim, check_space, tree, tree_of};

fn new(blocks: usize, block: usize) -> (Fs, Sim) {
    let mut disk = Sim::new(blocks, block);
    let mut fs = Fs::new();
    fs.format(&mut disk).unwrap();
    (fs, disk)
}

#[test]
fn files_keep_what_was_put_in_them() {
    let (mut fs, mut disk) = new(32, 1024);
    let mut rng = Rng(3);
    // Around the borders of units and blocks.
    for length in [0, 1, 247, 248, 249, 495, 496, 991, 992, 993, 1984, 5000] {
        let data = rng.bytes(length);
        fs.put(&mut disk, "a", &data).unwrap();
        let mut buf = vec![0; length];
        assert_eq!(fs.get(&mut disk, "a", &mut buf), Ok(length));
        assert_eq!(buf, data);
        assert_eq!(fs.size(&mut disk, "a"), Ok(length as u32));
        fs.mount(&mut disk).unwrap();
        assert_eq!(fs.get(&mut disk, "a", &mut buf), Ok(length));
        assert_eq!(buf, data);
        if length > 0 {
            let short = &mut vec![0; length - 1];
            assert_eq!(fs.get(&mut disk, "a", short), Err(Error::BufferTooSmall));
        }
        let all = tree(&mut fs, &mut disk).unwrap();
        check_space(&fs, &disk.info, &all);
    }
    fs.remove(&mut disk, "a").unwrap();
    assert_eq!(fs.get(&mut disk, "a", &mut []), Err(Error::NotFound));
}

#[test]
fn appending_in_any_pieces_gives_the_same_file() {
    let mut rng = Rng(4);
    for how in [1, 7, 100, 248, 500] {
        let (mut fs, mut disk) = new(32, 1024);
        let data = rng.bytes(6000);
        for (n, part) in data.chunks(how).enumerate() {
            fs.append(&mut disk, "log", part).unwrap();
            if n % 13 == 5 {
                fs.mount(&mut disk).unwrap();
            }
        }
        let all = tree(&mut fs, &mut disk).unwrap();
        assert_eq!(all, tree_of(&[("log", Some(&data))]), "pieces of {how}");
        check_space(&fs, &disk.info, &all);
    }
}

#[test]
fn reading_starts_where_seek_says() {
    let (mut fs, mut disk) = new(32, 1024);
    let data = Rng(5).bytes(3000);
    fs.put(&mut disk, "a", &data).unwrap();
    let mut file = fs.open(&mut disk, "a", Open::Read).unwrap();
    for at in [0, 5, 247, 248, 991, 992, 2975, 2976, 2999, 3000] {
        fs.seek(&mut file, at as u32).unwrap();
        let mut buf = [0; 300];
        let n = fs.read(&mut disk, &mut file, &mut buf).unwrap();
        assert_eq!(n, 300.min(3000 - at));
        assert_eq!(buf[..n], data[at..at + n]);
    }
    assert_eq!(fs.seek(&mut file, 3001), Err(Error::Outside));
    let wrong = fs.write(&mut disk, &mut file, b"x");
    assert_eq!(wrong, Err(Error::NotOpen));
    fs.close(&mut disk, file).unwrap();
}

#[test]
fn a_file_changes_only_at_sync() {
    let (mut fs, mut disk) = new(16, 1024);
    let (old, new) = (vec![1; 2000], vec![2; 1500]);
    fs.put(&mut disk, "a", &old).unwrap();
    let before = fs.space();
    let mut file = fs.open(&mut disk, "a", Open::Replace).unwrap();
    fs.write(&mut disk, &mut file, &new).unwrap();
    // Another start does not see it.
    let mut buf = vec![0; 2000];
    let copy = &mut disk.clone();
    let mut other = Fs::new();
    other.mount(copy).unwrap();
    assert_eq!(other.get(copy, "a", &mut buf), Ok(2000));
    assert_eq!(buf, old);
    // Without `close`, the new content is dropped and its room comes back.
    fs.discard(&mut disk, file).unwrap();
    assert_eq!(fs.space(), before);
    assert_eq!(fs.get(&mut disk, "a", &mut buf), Ok(2000));
    assert_eq!(buf, old);

    let mut file = fs.open(&mut disk, "a", Open::Append).unwrap();
    fs.write(&mut disk, &mut file, b"tail").unwrap();
    fs.sync(&mut disk, &mut file).unwrap();
    fs.write(&mut disk, &mut file, b"lost").unwrap();
    fs.discard(&mut disk, file).unwrap();
    assert_eq!(fs.size(&mut disk, "a"), Ok(2004));
}

#[test]
fn folders_and_moving() {
    let (mut fs, mut disk) = new(32, 1024);
    let d = &mut disk;
    fs.create_dir(d, "docs").unwrap();
    fs.create_dir(d, "docs/old").unwrap();
    fs.put(d, "docs/a.txt", b"a").unwrap();
    fs.put(d, "a.txt", b"other").unwrap();
    assert_eq!(fs.create_dir(d, "docs"), Err(Error::Exists));
    assert_eq!(fs.create_dir(d, "a.txt"), Err(Error::Exists));
    assert_eq!(fs.put(d, "docs", b""), Err(Error::WrongKind));
    assert_eq!(fs.put(d, "a.txt/b", b""), Err(Error::WrongKind));
    assert_eq!(fs.put(d, "none/b", b""), Err(Error::NotFound));
    assert_eq!(fs.remove(d, "docs"), Err(Error::NotEmpty));
    // Replaces, in one step.
    fs.rename(d, "a.txt", "docs/a.txt").unwrap();
    assert_eq!(
        tree(&mut fs, d).unwrap(),
        tree_of(&[
            ("docs", None),
            ("docs/a.txt", Some(b"other")),
            ("docs/old", None)
        ])
    );
    // A folder moves with everything in it.
    fs.create_dir(d, "x").unwrap();
    fs.rename(d, "docs", "x/papers").unwrap();
    let moved = tree_of(&[
        ("x", None),
        ("x/papers", None),
        ("x/papers/a.txt", Some(b"other")),
        ("x/papers/old", None),
    ]);
    assert_eq!(tree(&mut fs, d).unwrap(), moved);
    // It cannot go into itself, and nothing goes over a folder.
    assert_eq!(fs.rename(d, "x", "x/papers/x"), Err(Error::BadName));
    assert_eq!(fs.rename(d, "x", "x/x"), Err(Error::BadName));
    assert_eq!(
        fs.rename(d, "x/papers/a.txt", "x/papers/old"),
        Err(Error::Exists)
    );
    assert_eq!(
        fs.rename(d, "x/papers/old", "x/papers/a.txt"),
        Err(Error::Exists)
    );
    assert_eq!(fs.rename(d, "x", "x"), Ok(()));
    assert_eq!(fs.rename(d, "none", "y"), Err(Error::NotFound));
    fs.mount(d).unwrap();
    assert_eq!(tree(&mut fs, d).unwrap(), moved);
    assert_eq!(fs.list(d, "x/papers/a.txt").err(), Some(Error::WrongKind));
}

#[test]
fn names_have_rules() {
    let (mut fs, mut disk) = new(16, 1024);
    let long = "x".repeat(MAX_NAME + 1);
    for bad in ["", "/", "/a", "a/", ".", "..", "a/../b", long.as_str()] {
        let result = fs.put(&mut disk, bad, b"");
        assert!(
            matches!(result, Err(Error::BadName | Error::NotFound)),
            "{bad}"
        );
    }
    fs.put(&mut disk, &long[1..], b"1").unwrap();
    fs.put(&mut disk, "Grüße.txt", b"2").unwrap();
    fs.put(&mut disk, ".hidden", b"3").unwrap();
    assert_eq!(tree(&mut fs, &mut disk).unwrap().len(), 3);
}

#[test]
fn copies_inside_and_between_volumes() {
    let (mut fs, mut disk) = new(32, 1024);
    let data = Rng(6).bytes(3333);
    fs.put(&mut disk, "a", &data).unwrap();
    fs.put(&mut disk, "b", b"old").unwrap();
    fs.copy(&mut disk, "a", None, "b").unwrap();
    assert_eq!(fs.copy(&mut disk, "a", None, "a"), Err(Error::Busy));
    let expected = tree_of(&[("a", Some(&data)), ("b", Some(&data))]);
    assert_eq!(tree(&mut fs, &mut disk).unwrap(), expected);

    let mut memory = [0x5A; 16384];
    let mut ram = RamDisk::new(&mut memory);
    let mut scratch = Fs::new();
    scratch.format(&mut ram).unwrap();
    let to = Some((&mut scratch, &mut ram as &mut dyn Disk));
    fs.copy(&mut disk, "b", to, "c").unwrap();
    assert_eq!(
        tree(&mut scratch, &mut ram).unwrap(),
        tree_of(&[("c", Some(&data))])
    );
    // Everything is closed again, also after an error.
    let none = fs.copy(&mut disk, "none", Some((&mut scratch, &mut ram)), "d");
    assert_eq!(none, Err(Error::NotFound));
    let bad = fs.copy(&mut disk, "b", Some((&mut scratch, &mut ram)), "e/f");
    assert_eq!(bad, Err(Error::NotFound));
    fs.remove(&mut disk, "b").unwrap();
    scratch.remove(&mut ram, "c").unwrap();
}

#[test]
fn a_file_has_one_writer_or_several_readers() {
    let (mut fs, mut disk) = new(16, 1024);
    let d = &mut disk;
    fs.create_dir(d, "x").unwrap();
    fs.put(d, "x/a", b"1").unwrap();
    fs.put(d, "b", b"2").unwrap();
    let one = fs.open(d, "x/a", Open::Read).unwrap();
    let two = fs.open(d, "x/a", Open::Read).unwrap();
    assert_eq!(fs.open(d, "x/a", Open::Append).err(), Some(Error::Busy));
    assert_eq!(fs.remove(d, "x/a"), Err(Error::Busy));
    assert_eq!(fs.rename(d, "x/a", "c"), Err(Error::Busy));
    assert_eq!(fs.rename(d, "b", "x/a"), Err(Error::Busy));
    fs.close(d, one).unwrap();
    fs.close(d, two).unwrap();
    // A new file keeps its folder.
    fs.create_dir(d, "y").unwrap();
    let new = fs.open(d, "y/new", Open::Replace).unwrap();
    assert_eq!(fs.remove(d, "y"), Err(Error::Busy));
    fs.close(d, new).unwrap();
    assert_eq!(fs.remove(d, "y"), Err(Error::NotEmpty));

    let mut open = Vec::new();
    for _ in 0..auris_fs::MAX_OPEN {
        open.push(fs.open(d, "b", Open::Read).unwrap());
    }
    assert_eq!(fs.open(d, "b", Open::Read).err(), Some(Error::TooManyOpen));
    // Mounting ends the use of all open files.
    fs.mount(d).unwrap();
    let mut file = open.pop().unwrap();
    assert_eq!(fs.read(d, &mut file, &mut [0; 4]), Err(Error::NotOpen));
    assert_eq!(fs.close(d, file), Err(Error::NotOpen));
}

/// Also for a file that is not on the disk yet. Otherwise one of the two would lose its data.
#[test]
fn a_new_file_has_one_writer_too() {
    let (mut fs, mut disk) = new(16, 1024);
    let d = &mut disk;
    fs.create_dir(d, "x").unwrap();
    fs.put(d, "b", b"b").unwrap();
    for how in [Open::Append, Open::Replace] {
        let mut one = fs.open(d, "a", how).unwrap();
        fs.write(d, &mut one, &[1; 1000]).unwrap();
        // Its name is taken, for everything.
        assert_eq!(fs.open(d, "a", Open::Append).err(), Some(Error::Busy));
        assert_eq!(fs.put(d, "a", b"2"), Err(Error::Busy));
        assert_eq!(fs.copy(d, "b", None, "a"), Err(Error::Busy));
        assert_eq!(fs.rename(d, "b", "a"), Err(Error::Busy));
        assert_eq!(fs.rename(d, "x", "a"), Err(Error::Busy));
        assert_eq!(fs.create_dir(d, "a"), Err(Error::Busy));
        assert_eq!(fs.get(d, "a", &mut []), Err(Error::NotFound));
        // The same name somewhere else is free, and so are other names.
        let two = fs.open(d, "x/a", Open::Append).unwrap();
        fs.put(d, "c", b"").unwrap();
        fs.sync(d, &mut one).unwrap();
        assert_eq!(fs.put(d, "a", b"2"), Err(Error::Busy));
        fs.close(d, one).unwrap();
        fs.discard(d, two).unwrap();
        fs.append(d, "a", &[2; 10]).unwrap();
        let all = tree(&mut fs, d).unwrap();
        assert_eq!(all["a"], Some([vec![1; 1000], vec![2; 10]].concat()));
        assert!(!all.contains_key("x/a"));
        check_space(&fs, &d.info, &all);
        fs.remove(d, "a").unwrap();
    }
}

#[test]
fn a_list_can_remove_what_it_finds() {
    let (mut fs, mut disk) = new(32, 1024);
    for n in 0..40 {
        fs.put(&mut disk, &format!("file{n}"), &[n; 20]).unwrap();
    }
    let mut seen = 0;
    let mut list = fs.list(&mut disk, "").unwrap();
    while let Some(entry) = fs.next_entry(&mut disk, &mut list).unwrap() {
        fs.remove(&mut disk, entry.name().unwrap()).unwrap();
        seen += 1;
    }
    assert_eq!(seen, 40);
    assert!(tree(&mut fs, &mut disk).unwrap().is_empty());
}

#[test]
fn nothing_is_formatted_by_itself() {
    let mut disk = Sim::new(16, 1024);
    let mut fs = Fs::new();
    assert_eq!(fs.mount(&mut disk), Err(Error::Blank));
    assert_eq!(fs.put(&mut disk, "a", b""), Err(Error::ReadOnly));
    // Not NotFound, which would mean that the volume was looked at.
    assert_eq!(fs.get(&mut disk, "a", &mut []), Err(Error::NotOpen));
    assert_eq!(fs.list(&mut disk, "").err(), Some(Error::NotOpen));
    assert!(fs.is_read_only());
    disk.data[15000] = 0xFE;
    let before = disk.data.clone();
    assert_eq!(fs.mount(&mut disk), Err(Error::Unknown));
    assert_eq!(disk.data, before);
    fs.format(&mut disk).unwrap();
    fs.put(&mut disk, "a", b"1").unwrap();
    // A new format wins against what was there.
    fs.format(&mut disk).unwrap();
    fs.mount(&mut disk).unwrap();
    assert!(tree(&mut fs, &mut disk).unwrap().is_empty());

    let mut small = Sim::new(4, 1024);
    assert_eq!(fs.format(&mut small), Err(Error::TooSmall));
    let mut large = Sim::new(auris_fs::MAX_BLOCKS * 2, 512);
    assert_eq!(fs.format(&mut large), Err(Error::TooLarge));
}

#[test]
fn mounting_writes_nothing_after_a_good_end() {
    let (mut fs, mut disk) = new(16, 1024);
    fs.put(&mut disk, "a", &[7; 3000]).unwrap();
    let before = disk.operations;
    for _ in 0..1000 {
        fs.mount(&mut disk).unwrap();
        assert_eq!(fs.size(&mut disk, "a"), Ok(3000));
    }
    assert_eq!(disk.operations, before);
    assert!(!fs.is_read_only());
    fs.mount_read_only(&mut disk).unwrap();
    assert!(fs.is_read_only());
    assert_eq!(fs.put(&mut disk, "a", b""), Err(Error::ReadOnly));
}

#[test]
fn a_disk_in_ram_keeps_the_rules_of_flash() {
    // Whatever was in the memory is gone.
    let mut memory = [0x5A; 1024];
    let mut ram = RamDisk::new(&mut memory);
    let mut buf = [0; 4];
    assert_eq!(ram.read(1020, &mut buf), Ok(()));
    assert_eq!(buf, [0xFF; 4]);
    assert_eq!(ram.read(2, &mut buf), Err(DiskError::Misaligned));
    assert_eq!(ram.write(0, &[1; 5]), Err(DiskError::Misaligned));
    assert_eq!(ram.write(2, &[1; 4]), Err(DiskError::Misaligned));
    assert_eq!(ram.write(1024, &[1; 4]), Err(DiskError::Outside));
    assert_eq!(ram.write(u64::MAX - 3, &[1; 4]), Err(DiskError::Outside));
    assert_eq!(ram.write(4, &[1; 4]), Ok(()));
    assert_eq!(ram.write(4, &[2; 4]), Err(DiskError::NotKept));
    assert_eq!(ram.erase(4, 512), Err(DiskError::Misaligned));
    assert_eq!(ram.erase(0, 512), Ok(()));
    assert_eq!(ram.write(4, &[2; 4]), Ok(()));
    assert_eq!(ram.read(4, &mut buf), Ok(()));
    assert_eq!(buf, [2; 4]);
}
