//! `auris ota recover`, with the bootloader's own code for recovery at the other end of a
//! pseudo-terminal. Only its flash is simulated.
#![cfg(unix)]

mod common;

use std::{
    fs::{self, File},
    io::{Read, Write},
    os::{fd::AsRawFd, unix::fs::PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use auris_boot::{
    Flash, Layout, Slot, check_image, crc32,
    recovery::{MAX_REPLY, MAX_REQUEST, PART, Reason, Recovery, Reply, Request},
};
use auris_ota_link::{Receiver, Writer, encode, room};
use auris_pack::{
    FlashLayout,
    layout::{ALL, MICRO, NANO},
};
use common::{Board, MAKING};

const SECTOR: usize = 4096;
const NUMBER: u32 = 3;
const TEXT: &[u8] = b"no program can start, waiting for `auris ota recover`\r\n";

/// Knows one project and compiles nothing.
const RUSTUP: &str = r#"case "$*" in
  "run esp rustc --version") echo 'rustc 1.100.0-nightly (0123 2026-11-16) (1.100.0.0)' ;;
  "run esp rustc --print=sysroot") echo "$HERE/sysroot" ;;
  "run esp cargo metadata "*) /bin/cat "$HERE/metadata.json" ;;
  *) echo "it does not compile" >&2; exit 1 ;;
esac"#;

/// Only says that it is there. Recovery does not write with it.
const ESPFLASH: &str = "#!/bin/sh\n[ \"$1\" = --version ] && echo 'espflash 4.7.0'\n";

/// One segment for data RAM, in six sectors.
fn program() -> Vec<u8> {
    let mut bytes = vec![0; 24];
    bytes[..2].copy_from_slice(&[0xE9, 1]);
    bytes[4..8].copy_from_slice(&0x4008_0000u32.to_le_bytes());
    bytes.extend(0x3FFB_0000u32.to_le_bytes());
    bytes.extend(22_000u32.to_le_bytes());
    bytes.extend((0..22_000u32).map(|i| (i.wrapping_mul(31) >> 3) as u8));
    bytes
}

/// A project with a finished build.
fn project(name: &str, layout: &FlashLayout) -> PathBuf {
    let (settings, profile) = match layout.name {
        "lite-1m" => ("lite\"\nflash_size = \"1MB", "lite with 1MB of flash"),
        "lite-512k" => ("lite\"\nflash_size = \"512KB", "lite with 512KB of flash"),
        "nano" => ("nano", "nano"),
        _ => ("micro", "micro"),
    };
    let _making = MAKING.lock();
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("recover-{name}"));
    let _ = fs::remove_dir_all(&folder);
    let linker = "sysroot/xtensa-esp-elf/1/xtensa-esp-elf/bin";
    for part in ["boards", "bin", "target/auris", linker] {
        fs::create_dir_all(folder.join(part)).unwrap();
    }
    let write = |file: &str, text: &str| fs::write(folder.join(file), text).unwrap();
    let record = auris_pack::record(layout, "app", program(), "0.1.0").unwrap();
    let flash = auris_pack::flash_image(layout, &[1; 64], &program(), &record).unwrap();
    let system = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let system = system.canonicalize().unwrap();
    let (system, here) = (system.display(), folder.display());
    common::program(
        &folder.join(linker).join("xtensa-esp32-elf-gcc"),
        common::GCC,
    );
    write(
        "auris.toml",
        &format!("schema = 1\n[app]\nprofile = \"{settings}\"\nboard = \"boards/device.toml\"\n"),
    );
    write(
        "boards/device.toml",
        "schema = 1\n[board]\nname = \"device\"\ntarget = \"esp32-wroom-32\"\n",
    );
    write(
        "metadata.json",
        &format!(
            r#"{{"packages":[{{"id":"device","name":"device","version":"0.1.0","targets":[{{"kind":["bin"],"name":"device"}}]}},{{"id":"auris","name":"auris-os","version":"0.0.0","source":null,"manifest_path":"{system}/crates/auris/Cargo.toml"}}],"resolve":{{"root":"device","nodes":[]}},"target_directory":"{here}/target"}}"#,
        ),
    );
    write(
        "target/auris/flash.json",
        &format!(
            r#"{{"name":"device","version":"0.1.0","profile":"{profile}","target":"esp32-wroom-32","auris":"{system}","crc32":{}}}"#,
            crc32(&flash)
        ),
    );
    fs::write(folder.join("target/auris/flash.bin"), &flash).unwrap();
    let rustup = format!("#!/bin/sh\nHERE='{here}'\n{RUSTUP}\n");
    for (file, text) in [("bin/rustup", &*rustup), ("bin/espflash", ESPFLASH)] {
        write(file, text);
        fs::set_permissions(folder.join(file), fs::Permissions::from_mode(0o755)).unwrap();
    }
    folder
}

/// Flash of 4 MiB that behaves like the real one: programming only clears bits.
struct Sim {
    data: Vec<u8>,
    changes: usize,
}

impl Sim {
    fn new() -> Self {
        Self {
            data: vec![0x5A; 4 << 20],
            changes: 0,
        }
    }
}

impl Flash for Sim {
    type Error = ();
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), ()> {
        buf.copy_from_slice(&self.data[offset as usize..][..buf.len()]);
        Ok(())
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), ()> {
        self.changes += usize::from(!data.is_empty());
        let there = &mut self.data[offset as usize..][..data.len()];
        there
            .iter_mut()
            .zip(data)
            .for_each(|(old, new)| *old &= new);
        Ok(())
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), ()> {
        self.changes += 1;
        self.data[offset as usize..][..SECTOR].fill(0xFF);
        Ok(())
    }
}

/// What happens to a request on the way.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fate {
    Arrives,
    /// One bit is wrong.
    Damaged,
    /// It arrives, but the reply is damaged.
    NoReply,
    /// It arrives, but a late reply to the one before comes first.
    Late,
    /// The device loses its power in place of it.
    Restart,
    /// The device has restarted just before, and hears it.
    Fresh,
    /// The device says that this is not the program.
    Refused,
    /// The cable is gone from here on.
    Gone,
}
use Fate::*;

type Fates = fn(usize) -> Fate;

/// Stops the command if it takes this for the answer.
const LATE: Reply = Reply::Refused(Reason::Flash);

fn framed(reply: &Reply, number: u16) -> Vec<u8> {
    let mut buffer = [0; room(MAX_REPLY)];
    let write = |to: &mut Writer| reply.write(&mut |bytes| to.put(bytes));
    encode(&mut buffer, reply.kind(), number, write)
        .unwrap()
        .to_vec()
}

/// Plays the bootloader until the test is over. `fates` says what happens to each request, counted
/// from 0. Returns the flash.
fn play(mut chip: File, layout: Layout, mut flash: Sim, fates: Fates, over: &AtomicBool) -> Sim {
    let mut cable = Receiver::<{ room(MAX_REQUEST) }>::new();
    let mut recovery = Recovery::new(&layout, NUMBER);
    let mut count = 0;
    chip.write_all(TEXT).unwrap();
    while !over.load(Ordering::Relaxed) {
        let mut ready = libc::pollfd {
            fd: chip.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: the file is open, and the call only changes `ready`.
        if unsafe { libc::poll(&mut ready, 1, 20) } <= 0 {
            continue;
        }
        let mut bytes = [0; 4096];
        let Ok(length) = chip.read(&mut bytes) else {
            continue;
        };
        for &byte in &bytes[..length] {
            // The frames are only taken apart here to count them. The device gets a copy.
            let Some(frame) = cable.take(byte) else {
                continue;
            };
            let fate = fates(count);
            count += 1;
            match fate {
                Damaged => {
                    let mut buffer = [0; room(MAX_REQUEST)];
                    let sent = encode(&mut buffer, frame.kind, frame.number, |to| {
                        to.put(frame.message)
                    });
                    let mut sent = sent.unwrap().to_vec();
                    let middle = sent.len() / 2;
                    sent[middle] ^= 1;
                    let mut line = Receiver::<{ room(MAX_REQUEST) }>::new();
                    assert!(sent.iter().all(|&byte| line.take(byte).is_none()));
                    continue;
                }
                Restart => {
                    recovery = Recovery::new(&layout, NUMBER);
                    chip.write_all(TEXT).unwrap();
                    continue;
                }
                Gone => {
                    count -= 1;
                    continue;
                }
                Fresh => recovery = Recovery::new(&layout, NUMBER),
                Late => chip
                    .write_all(&framed(&LATE, frame.number.wrapping_sub(1)))
                    .unwrap(),
                Refused => {
                    let reply = Reply::Refused(Reason::WrongImage);
                    chip.write_all(&framed(&reply, frame.number)).unwrap();
                    continue;
                }
                Arrives | NoReply => {}
            }
            let Some(reply) = recovery.answer(&mut flash, frame.kind, frame.message) else {
                continue;
            };
            let mut sent = framed(&reply, frame.number);
            if fate == NoReply {
                let middle = sent.len() / 2;
                sent[middle] ^= 1;
            }
            chip.write_all(&sent).unwrap();
            if reply == Reply::Starts {
                chip.write_all(b"slot A, version 0.1.0\r\n").unwrap();
            }
        }
    }
    flash
}

/// Runs `auris ota recover` against a device with this flash.
fn recover(folder: &Path, layout: &FlashLayout, flash: Sim, fates: Fates) -> (Output, Sim) {
    let board = Board::new();
    let (chip, on_device) = (board.chip(), layout.boot);
    let over = Arc::new(AtomicBool::new(false));
    let is_over = over.clone();
    let device = thread::spawn(move || play(chip, on_device, flash, fates, &is_over));
    board.unlock();
    let mut command: Command = common::auris(folder);
    command.env("PATH", folder.join("bin"));
    command.args(["ota", "recover", "--no-build", "--port", &board.name]);
    command.stdin(Stdio::null());
    let output = command.output().unwrap();
    over.store(true, Ordering::Relaxed);
    (output, device.join().unwrap())
}

#[track_caller]
fn assert_recovered(output: &Output, flash: &mut Sim, layout: &FlashLayout, kib: &str) {
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(text.contains(kib), "{kib:?} is not in {text}");
    let layout = &layout.boot;
    let image = check_image(flash, layout, Slot::A).unwrap();
    assert_eq!(image.unwrap().version, [0, 1, 0]);
    let slot = layout.slot_region(Slot::A);
    let (start, end) = (slot.start as usize, slot.end as usize);
    let outside = flash.data[..start].iter().chain(&flash.data[end..]);
    assert!(outside.into_iter().all(|&byte| byte == 0x5A));
}

#[track_caller]
fn assert_fails(output: &Output, code: i32, messages: &[&str]) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let text = String::from_utf8_lossy(&output.stderr);
    for message in messages {
        assert!(text.contains(message), "{message:?} is not in {text}");
    }
}

#[test]
fn a_program_gets_into_slot_a_in_every_profile() {
    for layout in &ALL {
        let folder = project(layout.name, layout);
        let (output, mut flash) = recover(&folder, layout, Sim::new(), |_| Arrives);
        assert_recovered(
            &output,
            &mut flash,
            layout,
            "sent     22 KiB, for a program of 22 KiB",
        );
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(text.contains("only if signed start is on"), "{text}");
    }
}

#[test]
fn damaged_requests_and_replies_are_sent_again() {
    let folder = project("damaged", &MICRO);
    let (output, mut flash) = recover(&folder, &MICRO, Sim::new(), |count| match count {
        1 | 4 | 12 => Damaged,
        6 | 20 => NoReply,
        _ => Arrives,
    });
    assert_recovered(
        &output,
        &mut flash,
        &MICRO,
        "sent     22 KiB, for a program of 22 KiB",
    );
}

#[test]
fn it_goes_on_after_restarts_of_the_device() {
    let folder = project("restarts", &MICRO);
    let (output, mut flash) = recover(&folder, &MICRO, Sim::new(), |count| match count {
        9 | 30 => Restart,
        _ => Arrives,
    });
    // Each time, one KiB of a sector was there, and is sent again. Nothing of a finished sector is.
    assert_recovered(
        &output,
        &mut flash,
        &MICRO,
        "sent     24 KiB, for a program of 22 KiB",
    );
    assert!(flash.changes < 45, "{} changes", flash.changes);
}

/// More often than it may restart without getting any further.
#[test]
fn restarts_do_not_add_up_while_it_gets_further() {
    let folder = project("many", &MICRO);
    let (output, mut flash) = recover(&folder, &MICRO, Sim::new(), |count| match count {
        // After each sector, and in the middle of the last one.
        7 | 15 | 24 | 34 | 45 | 54 | 64 => Fresh,
        _ => Arrives,
    });
    assert_recovered(&output, &mut flash, &MICRO, "for a program of 22 KiB");
}

#[test]
fn a_device_that_restarts_for_ever_is_reported() {
    let folder = project("for-ever", &MICRO);
    let (output, mut flash) = recover(&folder, &MICRO, Sim::new(), |count| match count {
        0..9 => Arrives,
        _ => Fresh,
    });
    assert_fails(
        &output,
        3,
        &["restarts again and again", "goes on where it stopped"],
    );
    let image = check_image(&mut flash, &MICRO.boot, Slot::A).unwrap();
    assert!(image.is_none());
}

#[test]
fn an_answer_may_come_only_at_the_third_try() {
    let folder = project("third", &MICRO);
    let (output, mut flash) = recover(&folder, &MICRO, Sim::new(), |count| match count {
        5 | 6 => Damaged,
        _ => Arrives,
    });
    let sent = "sent     22 KiB, for a program of 22 KiB";
    assert_recovered(&output, &mut flash, &MICRO, sent);
}

#[test]
fn a_late_reply_to_an_earlier_request_does_not_count() {
    let folder = project("late", &MICRO);
    let (output, mut flash) = recover(&folder, &MICRO, Sim::new(), |_| Late);
    let sent = "sent     22 KiB, for a program of 22 KiB";
    assert_recovered(&output, &mut flash, &MICRO, sent);
}

/// Hello, begin, five whole sectors of five requests each, and three for the last one.
const FINISH: usize = 1 + 1 + 5 * 5 + 3;

#[test]
fn a_wrong_program_is_reported() {
    let folder = project("wrong", &MICRO);
    let (output, _) = recover(&folder, &MICRO, Sim::new(), |count| match count {
        FINISH => Refused,
        _ => Arrives,
    });
    assert_fails(&output, 1, &["not the program that was sent"]);
}

#[test]
fn a_lost_last_reply_is_reported_as_such() {
    let folder = project("last", &MICRO);
    let (output, mut flash) = recover(&folder, &MICRO, Sim::new(), |count| match count {
        0..FINISH => Arrives,
        FINISH => NoReply,
        _ => Gone,
    });
    assert_fails(&output, 3, &["its last answer is missing", "auris monitor"]);
    let image = check_image(&mut flash, &MICRO.boot, Slot::A).unwrap();
    assert!(image.is_some(), "the program is there");
}

#[test]
fn the_same_command_goes_on_after_the_cable_was_gone() {
    let folder = project("cable", &MICRO);
    // Hello, begin, two sectors of five requests each, and a part of the third.
    let (output, mut flash) = recover(&folder, &MICRO, Sim::new(), |count| match count {
        0..14 => Arrives,
        _ => Gone,
    });
    assert_fails(
        &output,
        3,
        &["does not answer any more", "goes on where it stopped"],
    );
    let image = check_image(&mut flash, &MICRO.boot, Slot::A).unwrap();
    assert!(image.is_none(), "half a program must not start");
    let (output, mut flash) = recover(&folder, &MICRO, flash, |_| Arrives);
    assert_recovered(
        &output,
        &mut flash,
        &MICRO,
        "sent     14 KiB, for a program of 22 KiB",
    );
}

#[test]
fn a_build_for_another_profile_changes_nothing() {
    let folder = project("profile", &NANO);
    let (output, flash) = recover(&folder, &MICRO, Sim::new(), |_| Arrives);
    assert_fails(&output, 1, &["micro", "nano", "auris.toml"]);
    assert_eq!(flash.changes, 0);
}

#[test]
fn a_device_that_does_not_wait_is_reported() {
    let folder = project("silent", &MICRO);
    let (output, flash) = recover(&folder, &MICRO, Sim::new(), |_| Gone);
    assert_fails(&output, 3, &["no program on the device can start"]);
    assert_eq!(flash.changes, 0);
}

/// Noise and damaged frames get no reply, so they do not keep the bootloader from its restart
/// either.
#[test]
fn noise_on_the_line_does_nothing() {
    let mut flash = Sim::new();
    let mut line = Receiver::<{ room(MAX_REQUEST) }>::new();
    let mut recovery = Recovery::new(&MICRO.boot, NUMBER);
    let mut hears = |flash: &mut Sim, byte| {
        let frame = line.take(byte)?;
        recovery.answer(flash, frame.kind, frame.message)
    };
    let mut random = 1u32;
    for _ in 0..2_000_000 {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        assert_eq!(hears(&mut flash, random as u8), None);
    }
    // A real frame with any one bit wrong.
    let part = Request::Part {
        offset: 0,
        data: &[0x3C; PART],
    };
    let mut buffer = [0; room(MAX_REQUEST)];
    let write = |to: &mut Writer| part.write(&mut |bytes| to.put(bytes));
    let sent = encode(&mut buffer, part.kind(), 1, write).unwrap().to_vec();
    for bit in 0..sent.len() * 8 {
        let mut damaged = sent.clone();
        damaged[bit / 8] ^= 1 << (bit % 8);
        // The noise before it must not swallow what follows.
        for &byte in [0].iter().chain(&damaged).chain(&[0]) {
            let reply = hears(&mut flash, byte);
            assert_eq!(reply, None, "bit {bit}");
        }
    }
    assert_eq!(flash.changes, 0);
    assert!(sent.iter().any(|&byte| hears(&mut flash, byte).is_some()));
}
