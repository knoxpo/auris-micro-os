//! What `auris::storage` adds to `auris-fs`: one owner for each volume, on a simulated chip. The modules that
//! `auris::storage!` makes are tested with the example `files`.

#[allow(dead_code, reason = "shared with the tests of the kernel")]
#[path = "../../kernel/tests/sim/mod.rs"]
mod sim;

use auris::{
    Mutex, ThreadCx,
    storage::{Error, Files, Open, Volume},
};

static MEMORY: [Mutex<[u8; 8192]>; 2] = [const { Mutex::new([0; 8192]) }; 2];
#[cfg(feature = "shell")]
static SPARE: Mutex<[u8; 4096]> = Mutex::new([0; 4096]);
static ONE: Volume = Volume::__in_ram(&MEMORY[0]);
static TWO: Volume = Volume::__in_ram(&MEMORY[1]);
static FLASH: Volume = Volume::__in_flash(0, 0x8000, &MODULES[0]);
/// As in a second module of the same program, such as in its library.
static SAME_FLASH: Volume = Volume::__in_flash(0, 0x8000, &MODULES[1]);
static MODULES: [u8; 2] = [0; 2];

fn names(cx: &ThreadCx, files: &Files, path: &str) -> Vec<String> {
    let list = files.list(cx, path).unwrap();
    list.map(|e| e.unwrap().name().unwrap().to_owned())
        .collect()
}

fn text(cx: &ThreadCx, files: &Files, path: &str) -> String {
    let mut buf = [0; 64];
    let length = files.get(cx, path, &mut buf).unwrap();
    String::from_utf8(buf[..length].to_vec()).unwrap()
}

/// One test, because the simulated chip starts once.
#[test]
fn volumes_and_files() {
    sim::boot(|cx| {
        by_position(cx);
        let one = TWO.mount(cx).unwrap();
        let two = ONE.format(cx).unwrap();
        files(cx, &one);
        // In both orders of their places in memory.
        for (from, to) in [(&one, &two), (&two, &one)] {
            from.put(cx, "a", b"copied").unwrap();
            from.copy(cx, "a", to, "b").unwrap();
            assert_eq!(text(cx, to, "b"), "copied");
            from.copy(cx, "a", from, "c").unwrap();
            assert_eq!(text(cx, from, "c"), "copied");
        }
        // Another thread uses the same files, and finds what was there.
        sim::spawn("other", 9, |cx| {
            let same = TWO.mount(cx).unwrap();
            assert_eq!(text(cx, &same, "c"), "copied");
        });
        #[cfg(feature = "shell")]
        shell::commands(cx);
        // The computer has no such flash.
        assert_eq!(FLASH.mount(cx).err(), Some(Error::DiskGone));
        assert_eq!(SAME_FLASH.mount(cx).err(), Some(Error::Busy));
        assert_eq!(SAME_FLASH.erase(cx, 0, 4096), Err(Error::Busy));
    });
}

fn by_position(cx: &ThreadCx) {
    let mut buf = [0; 4];
    ONE.read(cx, 0, &mut buf).unwrap();
    assert_eq!(buf, [0xFF; 4], "erased before its first use");
    ONE.write(cx, 8188, &[1, 2, 3, 4]).unwrap();
    assert_eq!(ONE.write(cx, 8192, &[1; 4]), Err(Error::DiskOutside));
    ONE.read(cx, 8188, &mut buf).unwrap();
    assert_eq!(buf, [1, 2, 3, 4], "only the first use erases");
    // Nothing is erased that somebody wrote.
    assert_eq!(ONE.mount(cx).err(), Some(Error::Unknown));
    ONE.read(cx, 8188, &mut buf).unwrap();
    assert_eq!(buf, [1, 2, 3, 4]);
    ONE.erase(cx, 7680, 512).unwrap();
    ONE.mount(cx).unwrap();
    assert_eq!(ONE.write(cx, 0, &[0; 4]), Err(Error::Busy));
    assert_eq!(ONE.erase(cx, 0, 512), Err(Error::Busy));
}

fn files(cx: &ThreadCx, disk: &Files) {
    let mut file = disk.open(cx, "log", Open::Append).unwrap();
    file.write(b"kept").unwrap();
    file.sync().unwrap();
    file.write(b" lost").unwrap();
    assert_eq!(disk.remove(cx, "log"), Err(Error::Busy));
    // Without `close`, only what was synced stays, and the file is free again.
    drop(file);
    assert_eq!(text(cx, disk, "log"), "kept");
    for _ in 0..10 {
        drop(disk.open(cx, "log", Open::Read).unwrap());
    }

    let mut file = disk.open(cx, "log", Open::Append).unwrap();
    file.write(b" closed").unwrap();
    file.close().unwrap();
    let mut file = disk.open(cx, "log", Open::Read).unwrap();
    let mut buf = [0; 6];
    file.seek(5).unwrap();
    assert_eq!(file.read(&mut buf), Ok(6));
    assert_eq!(&buf, b"closed");
    file.close().unwrap();

    disk.create_dir(cx, "docs").unwrap();
    disk.rename(cx, "log", "docs/log").unwrap();
    disk.append(cx, "docs/log", b"!").unwrap();
    assert_eq!(names(cx, disk, ""), ["docs"]);
    assert_eq!(names(cx, disk, "docs"), ["log"]);
    assert_eq!(disk.size(cx, "docs/log"), Ok(12));
    assert_eq!(disk.size(cx, "log"), Err(Error::NotFound));

    let before = disk.space(cx).unwrap();
    assert_eq!(disk.put(cx, "large", &[7; 9000]), Err(Error::Full));
    assert_eq!(disk.size(cx, "large"), Err(Error::NotFound));
    assert_eq!(disk.space(cx), Ok(before));
    disk.remove(cx, "docs/log").unwrap();
    disk.remove(cx, "docs").unwrap();

    // A file from before does not fit the new volume.
    let mut file = disk.open(cx, "old", Open::Append).unwrap();
    TWO.format(cx).unwrap();
    assert_eq!(file.write(b"x"), Err(Error::NotOpen));
    drop(file);
    assert_eq!(names(cx, disk, ""), [""; 0]);
}

/// The commands of the shell, on the same volumes. In flash, `scripts/shell_test.sh` tries them.
#[cfg(feature = "shell")]
mod shell {
    use auris::{ThreadCx, shell::Commands, storage::Volume};
    use auris_link::Reader;
    use auris_shell::{BUFFER, Device, NotChanged, Shell, State, Thread};

    use super::{ONE, TWO};

    static SPARE: Volume = Volume::__in_ram(&super::SPARE);
    auris::__storage_commands! { "one" => ONE, "two" => TWO, "spare" => SPARE }
    const COMMANDS: &Commands = auris::shell::commands![ls, cat, write, cp, mv, rm, mkdir, space];

    struct Chip;

    impl Device for Chip {
        fn version(&mut self) -> Option<([u16; 3], State)> {
            None
        }
        fn uptime(&mut self) -> u64 {
            0
        }
        fn threads(&mut self, _: &mut dyn FnMut(usize, Thread)) {}
        fn crash(&mut self, _: u32) -> Option<auris_crash::Record> {
            None
        }
        fn set_priority(&mut self, _: u8, _: u8) -> Result<&'static str, NotChanged> {
            Err(NotChanged::NoThread)
        }
        fn stop(&mut self) {}
        fn restart(&mut self) {}
    }

    /// Types one line, and returns what comes behind it.
    fn typed(line: &str) -> String {
        // SAFETY: the test runs in a thread of the simulated chip.
        let cx = unsafe { ThreadCx::new() };
        let mut reader = Reader::<BUFFER>::new();
        let mut shell = Shell::new("test", COMMANDS);
        let mut shown = Vec::new();
        for byte in format!("\r{line}\r").bytes() {
            if let Some(input) = reader.take(byte) {
                shell.take(&input, &cx, &mut Chip, &mut |bytes| shown.extend(bytes));
            }
        }
        let shown = String::from_utf8(shown).unwrap();
        let (_, answer) = shown.rsplit_once(&format!("{line}\r\n")).unwrap();
        answer.replace('\r', "")
    }

    pub fn commands(cx: &ThreadCx) {
        let one = ONE.mount(cx).unwrap();
        for name in ["a", "b", "c"] {
            one.remove(cx, name).unwrap();
        }
        let long = "n".repeat(65);
        for (line, answer) in [
            ("write one/a.txt \"two words\"", ""),
            ("cat one/a.txt", "two words\n"),
            ("mkdir one/docs", ""),
            ("mv one/a.txt one/docs/a.txt", ""),
            ("cp one/docs/a.txt two/copy", ""),
            ("cat two/copy", "two words\n"),
            ("ls one", "  folder docs\n"),
            ("ls one/docs", "       9 a.txt\n"),
            ("rm one/docs", "the folder is not empty"),
            ("mv one/docs/a.txt two/x", "this only works in one volume"),
            ("cat one/none", "there is no such file or folder"),
            (
                "mkdir one/docs",
                "there is something with this name already",
            ),
            (&format!("mkdir one/{long}"), "a name has 1 to 64 bytes"),
            ("ls spare", "the program has not mounted this volume"),
            ("ls", "does not take these arguments"),
            ("cat settings/1", "a path begins with a volume"),
            ("cat one/../two/copy", "a name has 1 to 64 bytes"),
            ("space", "of 8192 bytes are free\n"),
        ] {
            let shown = typed(line);
            let good = match answer {
                "" => !shown.contains("error") && shown.lines().count() <= 1,
                _ => shown.contains(answer),
            };
            assert!(good, "{line}: {shown:?}");
        }
        // Open in the program, and full.
        one.put(cx, "held", b"x").unwrap();
        let file = one.open(cx, "held", super::Open::Read).unwrap();
        assert!(typed("rm one/held").contains("the program has this file open"));
        drop(file);
        one.put(cx, "raw", b"\x1b[2J\xff").unwrap();
        assert!(typed("cat one/raw").contains("\\x1b[2J\\xff\n"));
        one.put(cx, "big", &[b'.'; 2500]).unwrap();
        let copies =
            (0..9).find(|n| typed(&format!("cp one/big one/{n}")).contains("the volume is full"));
        let copies = copies.expect("it gets full");
        assert!(!super::names(cx, &one, "").contains(&copies.to_string()));
        assert!(typed("cp one/big one/docs/a.txt").contains("the volume is full"));
        assert!(typed("cat one/docs/a.txt").contains("two words\n"));
    }
}
