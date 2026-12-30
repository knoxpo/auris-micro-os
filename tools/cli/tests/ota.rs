//! `auris ota`, with the code that the device runs on the other end of a pseudo terminal. Its flash
//! is simulated, its signature check and its bootloader are the real ones.
#![cfg(unix)]

mod common;
#[path = "../../../crates/ota/tests/common/mod.rs"]
mod device;

use std::{
    fs::{self, File},
    io::{Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{PermissionsExt, symlink},
    },
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle, sleep},
    time::{Duration, Instant},
};

use auris_boot::Slot;
use auris_link::{Input, Reader};
use auris_ota::{Device, Keys, MAX_MANIFEST, NotReady};
use auris_ota_link::{BUFFER, Receiver, Reply, Service, encode};
use common::{Board, MAKING, auris};
use device::{FLASH, LAYOUT, PROGRESS, SIZE, Sim};
use p256::ecdsa::{Signature, SigningKey, signature::Signer};
use sha2::{Digest, Sha256};

/// Parts of 1 KiB. Hello and offer come before them, and the finish after them.
const PARTS: usize = (SIZE as usize).div_ceil(1024);

/// What happens to a frame on the way.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fate {
    Arrives,
    Lost,
    Damaged,
    Doubled,
    /// Only the first half gets there.
    Cut,
    /// A few bytes in the middle are missing.
    Short,
    /// It comes only after the next one.
    Late,
    /// It comes once more, right before the next one.
    Again,
}
use Fate::*;

type Fates = fn(usize) -> Fate;

struct Chip {
    flash: Sim,
    slot: Slot,
    line: Reader<BUFFER>,
    service: Service,
    ready: Result<(), NotReady>,
    /// The program never agrees to the restart.
    stays: bool,
    fault: Option<Fault>,
    /// All frames that came.
    seen: Vec<Vec<u8>>,
    /// How many frames came and went.
    requests: usize,
    replies: usize,
    to_device: Fates,
    to_computer: Fates,
    /// This request and all later ones never arrive.
    cut_at: usize,
    /// Resets the chip in place of these requests.
    resets_at: Vec<usize>,
    resets: usize,
    /// This version crashes in its trial.
    broken: Option<u16>,
    /// How long that takes, and the whole trial.
    crash_after: Duration,
    trial: Duration,
    selected: Option<Instant>,
    started: Instant,
    late: Option<Vec<u8>>,
    again: Option<Vec<u8>>,
}

/// A device that never gets any further.
#[derive(Clone, Copy)]
enum Fault {
    /// It drops each part, and asks for the first one again.
    Stuck,
    /// It does not know the release at each part.
    Forgets,
}

impl Chip {
    fn new(flash: Sim) -> Self {
        Self {
            flash,
            slot: Slot::A,
            line: Reader::new(),
            service: Service::new(),
            ready: Ok(()),
            stays: false,
            fault: None,
            seen: Vec::new(),
            requests: 0,
            cut_at: usize::MAX,
            replies: 0,
            to_device: |_| Arrives,
            to_computer: |_| Arrives,
            resets_at: Vec::new(),
            resets: 0,
            broken: None,
            crash_after: Duration::from_millis(100),
            trial: Duration::from_millis(300),
            selected: None,
            started: Instant::now(),
            late: None,
            again: None,
        }
    }

    fn reset(&mut self) {
        let (_, choice) = device::boot(&mut self.flash);
        self.slot = choice.slot;
        self.line = Reader::new();
        self.service = Service::new();
        self.selected = None;
        self.started = Instant::now();
        self.resets += 1;
    }

    fn version(&mut self) -> u16 {
        let at = LAYOUT.image_record(self.slot);
        let record = auris_boot::ImageRecord::from_bytes(&device::read(&mut self.flash, at));
        record.unwrap().version[1]
    }

    /// What the program does beside updates.
    fn live(&mut self) {
        let trial = auris_boot::on_trial(&mut self.flash, &LAYOUT, self.slot).unwrap();
        let ran = self.started.elapsed();
        let version = self.version();
        if trial && self.broken == Some(version) && ran > self.crash_after {
            self.reset();
        } else if trial && ran > self.trial {
            auris_boot::confirm(&mut self.flash, &LAYOUT, self.slot).unwrap();
        }
        if self.service.is_selected() {
            let selected = *self.selected.get_or_insert_with(Instant::now);
            if selected.elapsed() > Duration::from_millis(100) && self.ready.is_ok() && !self.stays
            {
                self.reset();
            }
        }
    }

    /// Takes one frame from the computer, and returns what the chip sends.
    fn take(&mut self, frame: &[u8]) -> Vec<u8> {
        let number = self.requests;
        self.requests += 1;
        self.seen.push(frame.to_vec());
        if number >= self.cut_at {
            return Vec::new();
        }
        if self.resets_at.contains(&number) {
            self.reset();
            return b"ets Jul 29 2019\r\nstarting\n".to_vec();
        }
        if frame.len() > 1000 {
            match self.fault {
                Some(Fault::Stuck) => return stay(frame),
                Some(Fault::Forgets) => self.service = Service::new(),
                None => {}
            }
        }
        let mut arrives = bend(frame, (self.to_device)(number), &mut self.late);
        arrives.splice(..0, *b"typed text\r");
        let keys = [(5, public_key())];
        let device = Device {
            layout: LAYOUT,
            progress: Some(PROGRESS),
            running: self.slot,
            product: "lamp",
            board_revision: 3,
            epoch: 2,
            bootloader: 4,
            flash_layout: 1,
            verifier: Keys(&keys),
        };
        let mut out = Vec::new();
        for byte in arrives {
            let Some(Input::Frame(frame)) = self.line.take(byte) else {
                continue;
            };
            let ready = self.ready;
            let mut reply = None;
            self.service.take(
                &frame,
                &device,
                &mut self.flash,
                || (),
                || ready,
                |bytes, _| reply = Some(bytes.to_vec()),
            );
            if let Some(reply) = reply {
                let fate = (self.to_computer)(self.replies);
                self.replies += 1;
                out.extend(b"the program prints this\n");
                out.extend(self.again.take().unwrap_or_default());
                if fate == Again {
                    self.again = Some(reply.clone());
                }
                out.extend(bend(&reply, fate, &mut None));
                out.extend(b"and this");
            }
        }
        out
    }
}

/// Answers a part as if it had not come.
fn stay(part: &[u8]) -> Vec<u8> {
    let mut receiver = Receiver::<1100>::new();
    let frame = part.iter().find_map(|&byte| {
        let frame = receiver.take(byte)?;
        Some((frame.number, frame.message.to_vec()))
    });
    let (number, message) = frame.unwrap();
    let reply = Reply::Ready {
        release: u32::from_le_bytes(message[..4].try_into().unwrap()),
        next: 0,
        part: 1024,
    };
    let mut buffer = [0; 64];
    encode(&mut buffer, reply.kind(), number, |to| reply.write(to))
        .unwrap()
        .to_vec()
}

fn bend(frame: &[u8], fate: Fate, late: &mut Option<Vec<u8>>) -> Vec<u8> {
    let half = frame.len() / 2;
    let mut out = match fate {
        Arrives | Again => frame.to_vec(),
        Lost => Vec::new(),
        Damaged => {
            let mut bytes = frame.to_vec();
            bytes[half] ^= 0x10;
            bytes
        }
        Doubled => [frame, frame].concat(),
        Cut => frame[..half].to_vec(),
        Short => [&frame[..half], &frame[half + 3..]].concat(),
        Late => {
            return late.replace(frame.to_vec()).unwrap_or_default();
        }
    };
    out.extend(late.take().unwrap_or_default());
    out
}

/// A board that runs a program which takes updates.
struct Running {
    board: Board,
    chip: Arc<Mutex<Chip>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Running {
    fn new(chip: Chip) -> Self {
        let board = Board::new();
        let mut line = board.chip();
        let chip = Arc::new(Mutex::new(chip));
        let stop = Arc::new(AtomicBool::new(false));
        let (shared, stopped) = (chip.clone(), stop.clone());
        let thread = thread::spawn(move || play(&mut line, &shared, &stopped));
        Self {
            board,
            chip,
            stop,
            thread: Some(thread),
        }
    }

    /// Waits until so many frames have come.
    #[track_caller]
    fn wait_for(&self, requests: usize) {
        let end = Instant::now() + Duration::from_secs(60);
        while self.chip().requests < requests {
            assert!(Instant::now() < end, "only {} frames", self.chip().requests);
            sleep(Duration::from_millis(1));
        }
    }

    fn chip(&self) -> MutexGuard<'_, Chip> {
        self.chip.lock().unwrap()
    }

    fn command(&self, release: &str) -> Command {
        self.board.unlock();
        let mut command = in_folder(&["ota", "install", release, "--port", &self.board.name]);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        command
    }

    fn start(&self, release: &str) -> Child {
        let _making = MAKING.lock();
        self.command(release).spawn().unwrap()
    }

    fn install(&self, release: &str) -> Output {
        self.start(release).wait_with_output().unwrap()
    }

    /// Unplugs the cable. The chip has its own power, and stays as it is.
    fn unplug(mut self) -> Chip {
        self.stop.store(true, Ordering::Relaxed);
        self.thread.take().unwrap().join().unwrap();
        drop(self.board);
        let Ok(chip) = Arc::try_unwrap(self.chip) else {
            panic!("the thread has ended")
        };
        chip.into_inner().unwrap()
    }
}

fn play(line: &mut File, chip: &Mutex<Chip>, stop: &AtomicBool) {
    let mut bytes = [0; 4096];
    let mut frame = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        chip.lock().unwrap().live();
        let mut file = libc::pollfd {
            fd: line.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: the file is open, and the call only changes `file`.
        if unsafe { libc::poll(&mut file, 1, 5) } <= 0 {
            continue;
        }
        let count = line.read(&mut bytes).unwrap_or(0);
        for &byte in &bytes[..count] {
            // Everything from the computer is a frame, with a zero at both ends.
            frame.push(byte);
            if byte == 0 && frame.len() > 1 {
                let out = chip.lock().unwrap().take(&frame);
                frame.clear();
                let _ = line.write_all(&out);
            }
        }
    }
}

fn in_folder(args: &[&str]) -> Command {
    let mut command = auris(folder());
    // Without `lsof`, which would find this test itself at the port.
    command.env("PATH", "");
    command.env("AURIS_HOME", folder().join("home")).args(args);
    command
}

/// Holds a key, and releases 2, 3 and 4 that it signed. Everything was made by the command itself.
fn folder() -> &'static Path {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    FOLDER.get_or_init(|| {
        let folder = new_folder("ota");
        let run = |args: &[&str]| {
            let _making = MAKING.lock();
            let mut command = auris(&folder);
            command.env("AURIS_HOME", folder.join("home")).args(args);
            let output = command.output().unwrap();
            assert!(output.status.success(), "{output:?}");
        };
        run(&["ota", "key", "lamp", "--id", "5"]);
        run(&["ota", "key", "wrong", "--id", "5"]);
        let good = sign("lamp", "2,3", "2");
        for version in 1..=4 {
            fs::write(folder.join("flash.bin"), flash_file(version)).unwrap();
            run(&[&good[..], &["--out", &format!("{version}.ota")]].concat());
        }
        let wrong = folder.join("home/keys/wrong.key");
        let wrong = ["--key", wrong.to_str().unwrap()];
        run(&[&good[..], &wrong, &["--out", "wrong.ota"]].concat());
        run(&[&sign("lamp", "4", "2")[..], &["--out", "board.ota"]].concat());
        run(&[&sign("lamp", "2,3", "1")[..], &["--out", "epoch.ota"]].concat());
        run(&[
            &sign("clock", "2,3", "2")[..],
            &wrong,
            &["--out", "clock.ota"],
        ]
        .concat());
        folder
    })
}

/// `ota sign` for the simulated device. `--file` comes last.
fn sign<'a>(product: &'a str, boards: &'a str, epoch: &'a str) -> Vec<&'a str> {
    let mut args = vec!["ota", "sign", "--sequence", "7", "--product", product];
    args.extend(["--boards", boards, "--epoch", epoch, "--file", "flash.bin"]);
    args
}

fn new_folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// What `auris build` writes, but with an image that the tests of the update core know.
fn flash_file(version: u16) -> Vec<u8> {
    let mut flash = Sim::new(FLASH.size as usize);
    device::put(&mut flash, Slot::A, version);
    flash
        .data
        .truncate(LAYOUT.slot_region(Slot::A).end as usize);
    flash.data
}

fn public_key() -> [u8; 65] {
    static KEY: OnceLock<[u8; 65]> = OnceLock::new();
    *KEY.get_or_init(|| {
        let key = fs::read(folder().join("lamp.pub")).unwrap();
        key.try_into().unwrap()
    })
}

fn text(output: &Output) -> String {
    let all = [&output.stdout[..], &output.stderr].concat();
    String::from_utf8(all).unwrap()
}

#[track_caller]
fn assert_ends(output: &Output, code: i32, message: &str) {
    let text = text(output);
    assert_eq!(output.status.code(), Some(code), "{text}");
    assert!(text.contains(message), "{message:?} is not in {text}");
}

fn first() -> Chip {
    folder();
    Chip::new(device::from_cable())
}

#[test]
fn a_release_is_installed() {
    let device = Running::new(first());
    let output = device.install("2.ota");
    assert_ends(&output, 0, "Installed lamp 0.2.0 on ");
    assert_ends(&output, 0, "in place of 0.1.0, in ");
    assert_eq!(device.chip().version(), 2);
    // Hello, offer, parts, finish, and some to see the result.
    assert!(device.chip().requests > PARTS + 3);

    // In JSON, and from slot B to slot A.
    let mut command = device.command("3.ota");
    let output = command.arg("--json").output().unwrap();
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    for (key, value) in [
        ("ok", serde_json::json!(true)),
        ("product", "lamp".into()),
        ("version", "0.3.0".into()),
        ("version_before", "0.2.0".into()),
        ("continued_at", 0.into()),
        ("image_bytes", SIZE.into()),
    ] {
        assert_eq!(json[key], value, "{json}");
    }
    assert_eq!(device.chip().version(), 3);
}

/// Every kind of fault, in both directions, all the time.
#[test]
fn a_bad_line_only_takes_longer() {
    const FAULTS: [Fate; 6] = [Lost, Damaged, Doubled, Cut, Short, Late];
    for (to_device, to_computer) in [
        (
            // The last frames too: the number of the finish depends on what was lost before.
            (|n| {
                if n % 23 == 1 {
                    FAULTS[n / 23 % 6]
                } else {
                    Arrives
                }
            }) as Fates,
            (|_| Arrives) as Fates,
        ),
        (
            |_| Arrives,
            |n| {
                if n % 29 == 1 {
                    // See the next test for a late reply.
                    FAULTS[n / 29 % 5]
                } else {
                    Arrives
                }
            },
        ),
        (|_| Doubled, |_| Doubled),
    ] {
        let device = Running::new(Chip {
            to_device,
            to_computer,
            ..first()
        });
        assert_ends(&device.install("2.ota"), 0, "Installed lamp 0.2.0");
        assert_eq!(device.chip().version(), 2);
    }
}

/// Each reply comes twice, and the second time only with the next one. The number tells them apart, so
/// nothing is sent again.
#[test]
fn an_old_reply_does_not_count() {
    let device = Running::new(Chip {
        to_computer: |_| Again,
        ..first()
    });
    assert_ends(&device.install("2.ota"), 0, "Installed lamp 0.2.0");
    let mut seen = device.chip().seen.clone();
    seen.retain(|frame| frame.len() > 15);
    // All parts, the last of which is short, and the offer. The finish and hello are shorter.
    assert_eq!(seen.len(), PARTS + 1);
}

/// Otherwise a reply to an earlier `auris` could pass for one to this.
#[test]
fn numbers_do_not_start_the_same() {
    let device = Running::new(first());
    for _ in 0..2 {
        assert_ends(&device.install("1.ota"), 1, "it runs this version already");
    }
    let mut hellos = device.chip().seen.clone();
    hellos.retain(|frame| frame.len() < 14);
    assert_eq!(hellos.len(), 2);
    assert_ne!(hellos[0], hellos[1]);
}

/// Nobody says any more that the finish worked, because the device has restarted.
#[test]
fn a_lost_reply_to_the_finish_is_no_failure() {
    for (trial, broken, code, message) in [
        // It has confirmed itself when it is asked again, or it is still on trial.
        (300, None, 0, "Installed lamp 0.2.0"),
        (4000, None, 0, "Installed lamp 0.2.0"),
        // It went back before. The release is there, so it is only selected once more.
        (300, Some(2), 1, "The device went back to 0.1.0"),
    ] {
        let device = Running::new(Chip {
            to_computer: |n| if n == PARTS + 2 { Lost } else { Arrives },
            trial: Duration::from_millis(trial),
            broken,
            ..first()
        });
        assert_ends(&device.install("2.ota"), code, message);
        let new = if broken.is_some() { 1 } else { 2 };
        assert_eq!(device.chip().version(), new);
    }
}

/// After the finish, nobody may say that the old version still runs.
#[test]
fn a_break_after_the_finish_does_not_promise_the_old_version() {
    let device = Running::new(Chip {
        to_device: |n| if n < PARTS + 2 { Arrives } else { Lost },
        ..first()
    });
    let child = device.start("2.ota");
    device.wait_for(PARTS + 3);
    drop(device.unplug());
    let output = child.wait_with_output().unwrap();
    assert_ends(&output, 3, "the device may have the new version already");
    assert!(!text(&output).contains("still runs"), "{output:?}");
}

#[test]
fn a_program_that_is_not_ready_stops_the_transfer_for_a_while() {
    let device = Running::new(first());
    let child = device.start("2.ota");
    device.wait_for(30);
    device.chip().ready = Err(NotReady::OutputActive);
    let writes = device.chip().flash.log.len();
    sleep(Duration::from_millis(1500));
    assert_eq!(device.chip().flash.log.len(), writes);
    assert_eq!(device.chip().version(), 1);
    device.chip().ready = Ok(());
    let output = child.wait_with_output().unwrap();
    assert_ends(&output, 0, "Installed lamp 0.2.0");

    // For ever.
    let child = device.start("3.ota");
    let now = device.chip().requests;
    device.wait_for(now + 80);
    device.chip().ready = Err(NotReady::Power);
    let output = child.wait_with_output().unwrap();
    assert_ends(&output, 1, "it has too little power");
    assert_ends(&output, 1, "KiB were sent, and the device still runs 0.2.0");
}

#[test]
fn a_program_that_never_agrees_to_the_restart_is_named() {
    let device = Running::new(Chip {
        stays: true,
        ..first()
    });
    let output = device.install("2.ota");
    assert_ends(&output, 3, "but has not restarted yet");
    assert_eq!(device.chip().version(), 1);
}

#[test]
fn a_device_that_gets_no_further_is_given_up() {
    for (fault, code, message) in [
        (Fault::Stuck, 3, "answers in a way that this version"),
        (Fault::Forgets, 1, "it forgets the release each time"),
    ] {
        let device = Running::new(Chip {
            fault: Some(fault),
            ..first()
        });
        assert_ends(&device.install("2.ota"), code, message);
        assert!(device.chip().requests < 20);
    }
}

/// The line is cut at every part, and `auris` is killed while it waits for the reply. The next one
/// goes on with the next part, and everything arrives in the end.
#[test]
fn a_break_at_every_part_goes_on() {
    let device = Running::new(first());
    let mut breaks = 0;
    loop {
        // Hello, offer and one part arrive, but not the next one.
        let cut_at = device.chip().requests + 3;
        device.chip().cut_at = cut_at;
        let mut child = device.start("2.ota");
        device.wait_for(cut_at + 1);
        child.kill().unwrap();
        child.wait().unwrap();
        // It was the finish instead of a part.
        if device.chip().service.is_selected() || device.chip().version() == 2 {
            break;
        }
        breaks += 1;
    }
    assert_eq!(breaks, PARTS);
    device.chip().cut_at = usize::MAX;
    device.chip().reset();
    assert_ends(&device.install("2.ota"), 0, "it was there already");
}

/// The chip loses its power at some frames, among them the offer and the finish.
#[test]
fn a_restart_of_the_device_goes_on() {
    for resets_at in [
        vec![1],
        vec![2],
        vec![10, 90, 160],
        vec![PARTS + 2],
        vec![PARTS + 3],
    ] {
        let device = Running::new(Chip {
            resets_at: resets_at.clone(),
            ..first()
        });
        let output = device.install("2.ota");
        assert_ends(&output, 0, "Installed lamp 0.2.0");
        let mut chip = device.chip();
        assert_eq!(chip.version(), 2);
        // The planned restart into the new version can be one of them.
        assert!(chip.resets >= resets_at.len(), "{resets_at:?}");
    }
}

#[test]
fn a_cable_that_goes_away_is_reported_and_the_next_one_goes_on() {
    let device = Running::new(first());
    let child = device.start("2.ota");
    device.wait_for(100);
    let chip = device.unplug();
    let output = child.wait_with_output().unwrap();
    assert_ends(&output, 3, "lost the connection to ");
    let hint = "KiB were sent, and the device still runs 0.1.0. Run the same command again, and it goes on";
    assert_ends(&output, 3, hint);

    let device = Running::new(chip);
    let output = device.command("2.ota").arg("--json").output().unwrap();
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(json["continued_at"].as_u64().unwrap() > 90 * 1024, "{json}");
    assert_eq!(device.chip().version(), 2);
}

#[test]
fn a_device_that_stops_answering_is_reported() {
    let device = Running::new(Chip {
        to_computer: |n| if n < 50 { Arrives } else { Lost },
        ..first()
    });
    let output = device.install("2.ota");
    assert_ends(
        &output,
        3,
        "does not answer any more. 48 of 133 KiB were sent",
    );

    // Nothing but text.
    let mut device = Running::new(Chip {
        to_device: |_| Lost,
        ..first()
    });
    let child = device.start("2.ota");
    device.board.print(b"hello, running for 1 s\n\0\0\xFF\0");
    assert_ends(
        &child.wait_with_output().unwrap(),
        3,
        " answers. The device has to run a program",
    );
}

#[test]
fn ctrl_c_says_how_to_go_on() {
    let device = Running::new(first());
    device.board.unlock();
    let command = in_folder(&["ota", "install", "2.ota", "--port", &device.board.name]);
    let mut terminal = common::Terminal::start(command, 24, 200);
    device.wait_for(30);
    terminal.press(common::CTRL_C);
    assert_eq!(terminal.end(), Some(1));
    let text = terminal.screen.text();
    assert!(
        text.contains("Step 2 of 3  sending 0.2.0 to lamp, which runs 0.1.0"),
        "{text}"
    );
    assert!(text.contains("stopped by Ctrl-C. "), "{text}");
    assert!(
        text.contains("Run the same command again, and it goes on"),
        "{text}"
    );
    assert!(terminal.screen.cursor_shown);
    assert_ends(&device.install("2.ota"), 0, "Installed");

    // While it waits for the restart, the new version is there.
    device.chip().stays = true;
    device.board.unlock();
    let command = in_folder(&["ota", "install", "3.ota", "--port", &device.board.name]);
    let mut terminal = common::Terminal::start(command, 24, 200);
    let end = Instant::now() + Duration::from_secs(60);
    while !device.chip().service.is_selected() {
        assert!(Instant::now() < end);
        sleep(Duration::from_millis(1));
    }
    sleep(Duration::from_millis(500));
    terminal.press(common::CTRL_C);
    assert_eq!(terminal.end(), Some(1));
    let text = terminal.screen.text();
    assert!(
        text.contains("The device has the new version, and starts it by itself"),
        "{text}"
    );
}

#[test]
fn what_the_device_refuses_changes_nothing() {
    let device = Running::new(first());
    let before = device.chip().flash.data.clone();
    for (release, message) in [
        ("wrong.ota", "it does not know the key of this release"),
        ("clock.ota", "is lamp, but this release is for clock"),
        ("board.ota", "not for its board revision"),
        ("epoch.ota", "older security epoch"),
        ("1.ota", "it runs this version already"),
        ("large.ota", "the program is too large for it"),
    ] {
        if release == "large.ota" {
            write_large(&folder().join(release));
        }
        assert_ends(&device.install(release), 1, message);
    }
    device.chip().ready = Err(NotReady::Power);
    assert_ends(&device.install("2.ota"), 1, "it has too little power");
    assert!(device.chip().flash.data == before);
    assert_eq!(device.chip().flash.log, []);

    // An older version than the one that runs.
    let mut flash = device::from_cable();
    device::put(&mut flash, Slot::A, 3);
    let device = Running::new(Chip::new(flash));
    assert_ends(&device.install("2.ota"), 1, "it runs a newer version");
    assert_eq!(device.chip().flash.log, []);
}

/// A release that is signed with the right key, but larger than a slot.
fn write_large(file: &Path) {
    use sha2::{Digest, Sha256};
    let image = vec![7; LAYOUT.max_image() as usize + 4];
    let manifest = auris_ota::Manifest {
        size: image.len() as u32,
        sha256: Sha256::digest(&image).into(),
        ..device::manifest(2)
    };
    let mut buffer = [0; MAX_MANIFEST];
    let manifest = manifest.encode(&mut buffer).unwrap();
    let key = fs::read_to_string(folder().join("home/keys/lamp.key")).unwrap();
    let digits = key.trim_end().rsplit(' ').next().unwrap();
    let key: Vec<u8> = (0..32)
        .map(|i| u8::from_str_radix(&digits[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    let signature: Signature = SigningKey::from_slice(&key).unwrap().sign(manifest);
    let length = (manifest.len() as u16).to_le_bytes();
    let parts = [
        b"AURE\x01\x00",
        &length[..],
        &signature.to_bytes(),
        manifest,
        &image,
    ];
    fs::write(file, parts.concat()).unwrap();
}

#[test]
fn a_damaged_file_is_not_sent() {
    let device = Running::new(first());
    let good = fs::read(folder().join("2.ota")).unwrap();
    let changed = |at: usize| {
        let mut bytes = good.clone();
        bytes[at] ^= 1;
        bytes
    };
    let longer = [&good[..], b"x"].concat();
    for (bytes, message) in [
        (Vec::new(), "is not a release"),
        (flash_file(2), "is not a release"),
        (
            changed(4),
            "a format that this version of `auris` does not know",
        ),
        (good[..5].to_vec(), "is damaged: it is too short"),
        (good[..100].to_vec(), "is damaged: it is too short"),
        (changed(6), "is damaged"),
        (changed(72), "its manifest cannot be read"),
        (good[..good.len() - 1].to_vec(), "another length"),
        (longer, "another length"),
        (changed(good.len() - 1), "another checksum"),
    ] {
        fs::write(folder().join("damaged.ota"), bytes).unwrap();
        assert_ends(&device.install("damaged.ota"), 1, message);
    }
    assert_eq!(device.chip().requests, 0);
    // The checksum is right here, so only the device can see that somebody changed it.
    fs::write(folder().join("damaged.ota"), changed(20)).unwrap();
    let output = device.install("damaged.ota");
    assert_ends(&output, 1, "it does not know the key of this release");
    assert_eq!(device.chip().flash.log, []);
}

#[test]
fn a_version_that_fails_its_trial_goes_back() {
    let device = Running::new(Chip {
        broken: Some(3),
        ..first()
    });
    let output = device.install("3.ota");
    assert_ends(&output, 1, "The device went back to 0.1.0");
    assert_eq!(device.chip().version(), 1);
    // A working one can follow.
    assert_ends(&device.install("4.ota"), 0, "Installed lamp 0.4.0");
}

/// The first `auris` was stopped after the finish, and the next one comes during the trial.
#[test]
fn a_trial_that_was_on_already_can_fail_too() {
    let device = Running::new(Chip {
        broken: Some(2),
        crash_after: Duration::from_secs(5),
        trial: Duration::from_secs(60),
        ..first()
    });
    let mut child = device.start("2.ota");
    let end = Instant::now() + Duration::from_secs(60);
    while device.chip().version() != 2 {
        assert!(Instant::now() < end);
        sleep(Duration::from_millis(1));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    let begin = Instant::now();
    let output = device.install("2.ota");
    assert_ends(&output, 1, "The device went back to 0.1.0");
    assert!(begin.elapsed() < Duration::from_secs(30));
}

#[test]
fn keys_are_kept_well() {
    let folder = new_folder("ota-keys");
    let run = |args: &[&str]| {
        let _making = MAKING.lock();
        let mut command = auris(&folder);
        command.env("AURIS_HOME", folder.join("home"));
        command.args(["ota", "key"]).args(args).output().unwrap()
    };
    let mode = |file: &str| {
        let file = fs::metadata(folder.join(file)).unwrap();
        file.permissions().mode() & 0o777
    };
    assert_ends(&run(&[]), 2, "a name for the key is missing");
    assert_ends(&run(&["../lamp"]), 2, "is no name for a key");
    let output = run(&["lamp"]);
    assert_ends(&output, 0, "Made key 1 for lamp");
    assert_ends(&output, 0, "The private key is not encrypted");
    assert_eq!(
        (mode("home/keys"), mode("home/keys/lamp.key")),
        (0o700, 0o600)
    );
    let private = fs::read_to_string(folder.join("home/keys/lamp.key")).unwrap();
    let secret = private.trim_end().rsplit(' ').next().unwrap().to_owned();
    assert_eq!(secret.len(), 64);
    let public = fs::read(folder.join("lamp.pub")).unwrap();
    assert_eq!((public.len(), public[0]), (65, 4));

    // Whatever its name is, it says what each place gives away, and that no key belongs into both.
    let shell = run(&["shell-of-the-lamp", "--id", "2"]);
    for output in [&output, &shell, &run(&["lamp-shell", "--id", "3"])] {
        assert_ends(output, 0, "can replace the program on your devices");
        assert_ends(output, 0, "can run the commands of a release");
        assert_ends(
            output,
            0,
            "into one of two lists of the program, and never into both",
        );
    }
    assert_ends(
        &shell,
        0,
        "update::Product  (2, *include_bytes!(\"../shell-of-the-lamp.pub\")),",
    );
    assert_ends(
        &shell,
        0,
        "shell::Access    (2, include_bytes!(\"../shell-of-the-lamp.pub\")),",
    );

    // Another key is another one, and nothing is overwritten.
    let mut all = vec![output];
    all.push(run(&["other"]));
    assert_ends(&all[1], 0, "Made key 1 for other");
    assert_ne!(fs::read(folder.join("other.pub")).unwrap(), public);
    all.push(run(&["lamp"]));
    assert_ends(&all[2], 1, "is never overwritten");
    // Before a private key is made.
    fs::write(folder.join("taken.pub"), "mine").unwrap();
    let taken = run(&["taken"]);
    assert_ends(&taken, 1, "is never overwritten");
    assert!(!folder.join("home/keys/taken.key").exists());
    assert_ends(
        &run(&["taken", "--public", "--file", "home/keys/lamp.key"]),
        1,
        "is never overwritten",
    );
    assert_eq!(fs::read(folder.join("taken.pub")).unwrap(), b"mine");
    all.push(run(&["new", "--file", "home/keys/lamp.key"]));
    assert_ends(&all[3], 1, "is never overwritten");
    symlink("nothing", folder.join("link.key")).unwrap();
    all.push(run(&["new", "--file", "link.key"]));
    assert_ends(&all[4], 1, "is never overwritten");
    let now = || fs::read_to_string(folder.join("home/keys/lamp.key")).unwrap();
    assert!(now() == private);

    // The public half can be made again.
    fs::remove_file(folder.join("lamp.pub")).unwrap();
    all.push(run(&["lamp", "--public"]));
    assert_ends(&all[5], 0, "Wrote the public half of key 1 once more");
    assert_eq!(fs::read(folder.join("lamp.pub")).unwrap(), public);

    // Neither a loose nor a damaged file is used, and no message shows what is in it.
    let key = folder.join("home/keys/lamp.key");
    fs::set_permissions(&key, fs::Permissions::from_mode(0o640)).unwrap();
    all.push(run(&["lamp", "--public"]));
    assert_ends(&all[6], 1, "other people on this computer may read");
    fs::set_permissions(&key, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&key, private.replace("id 1", "id one")).unwrap();
    all.push(run(&["lamp", "--public"]));
    assert_ends(&all[7], 1, "is not a private key that `auris ota key` made");
    all.push(run(&["none", "--public"]));
    assert_ends(&all[8], 1, "cannot read the private key");
    for output in all {
        assert!(
            !text(&output).contains(&secret[..8]),
            "a message has the key"
        );
    }
}

#[test]
fn no_private_key_goes_where_git_takes_it() {
    let folder = new_folder("ota-git");
    let git = |args: &[&str]| {
        let _making = MAKING.lock();
        let status = Command::new("git").args(args).current_dir(&folder).status();
        assert!(status.unwrap().success());
    };
    git(&["init", "--quiet"]);
    let run = |args: &[&str]| {
        let _making = MAKING.lock();
        let mut command = auris(&folder);
        command.env("AURIS_HOME", folder.join("home"));
        command.args(["ota", "key"]).args(args).output().unwrap()
    };
    let message = "is in a Git repository that would take the private key";
    assert_ends(&run(&["lamp", "--file", "lamp.key"]), 1, message);
    assert_ends(&run(&["lamp"]), 1, message);
    assert!(!folder.join("lamp.key").exists() && !folder.join("home/keys/lamp.key").exists());
    fs::write(folder.join(".gitignore"), "*.key\n").unwrap();
    assert_ends(&run(&["lamp", "--file", "lamp.key"]), 0, "Made key 1");
}

/// Writes a file as `auris build` does, with this program in place of version 2.
fn write_program(name: &str, program: &[u8]) {
    let mut flash = flash_file(2);
    let (at, record_at) = (LAYOUT.slot(Slot::A), LAYOUT.image_record(Slot::A));
    flash[at as usize..][..program.len()].copy_from_slice(program);
    let record = auris_boot::ImageRecord {
        target: LAYOUT.target,
        length: SIZE,
        version: [0, 2, 0],
        sha256: sha2::Sha256::digest(program).into(),
    };
    flash[record_at as usize..][..60].copy_from_slice(&record.to_bytes());
    fs::write(folder().join(name), flash).unwrap();
}

/// No option helps, and nothing is written.
#[test]
fn a_program_with_an_open_shell_is_never_signed() {
    let folder = folder();
    let run = |args: &[&str]| {
        let _making = MAKING.lock();
        in_folder(args).output().unwrap()
    };
    let mark = b"\x01AurisShell\x01";
    let end = SIZE as usize - mark.len();
    const OPEN: &str = "a shell that is open to whoever has the cable";
    const NO_KEY: &str = "nobody could use the shell of this release";
    // Anywhere in the program, and with a kind of shell that does not exist yet.
    for (at, kind, why) in [
        (0, 1, OPEN),
        (1000, 1, OPEN),
        (1001, 9, OPEN),
        (end - 1, 0, OPEN),
        (1000, 3, NO_KEY),
    ] {
        let mut program = device::image(2).to_vec();
        program[at..at + mark.len()].copy_from_slice(mark);
        program[at + mark.len()] = kind;
        write_program("shell.bin", &program);
        let sign = ["ota", "sign", "--product", "lamp", "--file", "shell.bin"];
        for args in [
            &["--out", "shell.ota"][..],
            &["--out", "shell.ota", "--epoch", "0"],
            &["--out", "shell.ota", "--epoch", "0", "--json"],
            &["--epoch", "0"],
        ] {
            let output = run(&[&sign[..], args].concat());
            assert_ends(&output, 1, why);
        }
        assert!(!folder.join("shell.ota").exists() && !folder.join("lamp-0.2.0.ota").exists());
    }
    // One that asks for a signature is fine. But not beside an open one.
    let mut program = device::image(2).to_vec();
    program[1000..1000 + mark.len()].copy_from_slice(mark);
    program[1000 + mark.len()] = 2;
    write_program("shell.bin", &program);
    let args = ["ota", "sign", "--product", "lamp", "--file", "shell.bin"];
    let more = ["--out", "signed-shell.ota", "--epoch", "0"];
    let output = run(&[&args[..], &more].concat());
    assert_ends(&output, 0, "shell    only for the owner of a key");
    program[2000..2000 + mark.len()].copy_from_slice(mark);
    program[2000 + mark.len()] = 1;
    write_program("shell.bin", &program);
    let more = ["--out", "two-shells.ota", "--epoch", "0"];
    assert_ends(&run(&[&args[..], &more].concat()), 1, OPEN);
    // One byte of the mark is another one, so it is no mark.
    let mut program = device::image(2).to_vec();
    program[1000..1000 + mark.len()].copy_from_slice(mark);
    program[1005] ^= 1;
    write_program("shell.bin", &program);
    let args = ["ota", "sign", "--product", "lamp", "--file", "shell.bin"];
    let more = ["--out", "no-shell.ota", "--epoch", "0"];
    assert_ends(&run(&[&args[..], &more].concat()), 0, "Signed lamp 0.2.0");
}

/// Whoever has the cable could turn such a release back to a time that suits them.
#[test]
fn a_program_that_takes_the_time_from_the_cable_is_never_signed() {
    let mark = b"\x01AurisClock\x01";
    for (at, is_whole) in [
        (1000, true),
        (SIZE as usize - mark.len(), true),
        (1000, false),
    ] {
        let mut program = device::image(2).to_vec();
        program[at..at + mark.len()].copy_from_slice(mark);
        program[at + 3] ^= u8::from(!is_whole);
        write_program("clock.bin", &program);
        let _making = MAKING.lock();
        let args = ["ota", "sign", "--product", "lamp", "--file", "clock.bin"];
        let more = ["--out", "takes-time.ota", "--epoch", "0"];
        let output = in_folder(&[&args[..], &more].concat()).output().unwrap();
        match is_whole {
            true => assert_ends(&output, 1, "takes the time from whoever has the cable"),
            false => assert_ends(&output, 0, "Signed lamp 0.2.0"),
        }
        assert_eq!(folder().join("takes-time.ota").exists(), !is_whole);
    }
}

#[test]
fn signing_is_exact_and_repeatable() {
    let release = |name: &str| fs::read(folder().join(name)).unwrap();
    let run = |args: &[&str]| {
        let _making = MAKING.lock();
        in_folder(args).output().unwrap()
    };
    fs::write(folder().join("2.bin"), flash_file(2)).unwrap();
    let mut args = sign("lamp", "2,3", "2");
    *args.last_mut().unwrap() = "2.bin";
    args.extend(["--out", "again.ota"]);
    let output = run(&args);
    assert_ends(&output, 0, "Signed lamp 0.2.0 with key 5");
    assert!(release("again.ota") == release("2.ota"));
    // Nobody knows what made a file that comes from elsewhere, and the file beside the release says so.
    assert!(text(&output).contains("Nobody knows which tools made this file"));
    let about: serde_json::Value = serde_json::from_slice(&release("again.tools.json")).unwrap();
    assert!(about["tools"].is_null());
    assert_eq!(
        (&about["product"], &about["version"]),
        (&"lamp".into(), &"0.2.0".into())
    );
    let digest = Sha256::digest(release("again.ota"));
    let digest: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(about["sha256"], digest.as_str());
    // The manifest is what the encoder of the update core writes.
    let bytes = release("2.ota");
    let length = usize::from(u16::from_le_bytes([bytes[6], bytes[7]]));
    let manifest = auris_ota::Manifest::decode(&bytes[72..72 + length]).unwrap();
    assert_eq!((manifest.version, manifest.size), ([0, 2, 0], SIZE));
    assert_eq!((manifest.epoch, manifest.release, manifest.key), (2, 7, 5));
    assert_eq!(manifest.boards.as_slice(), [2, 3]);
    assert_eq!((manifest.product, manifest.target), ("lamp", LAYOUT.target));
    assert_eq!(manifest.sha256, device::manifest(2).sha256);
    // What `auris::update` compares them with.
    assert_eq!((manifest.settings, manifest.flash_layout), (1, 1));
    assert_eq!(manifest.oldest_bootloader, 0);
    let build: String = manifest.sha256[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(manifest.build, build);

    // The epoch of the program counts. A device would keep that one.
    let with_epochs = |epochs: &[u32]| {
        let mut program = device::image(2).to_vec();
        for (n, epoch) in epochs.iter().enumerate() {
            let at = 1000 + 100 * n;
            program[at..at + 12].copy_from_slice(b"\x01AurisEpoch\x01");
            program[at + 12..at + 16].copy_from_slice(&epoch.to_le_bytes());
        }
        write_program("epochs.bin", &program);
    };
    let epoch_of = |args: &[&str]| {
        let args = [
            &["ota", "sign", "--product", "lamp", "--file", "epochs.bin"][..],
            &["--out", "epochs.ota", "--json"],
            args,
        ];
        let output = run(&args.concat());
        let out = text(&output);
        let json = serde_json::from_str::<serde_json::Value>(out.trim());
        (output.status.code(), json.unwrap()["epoch"].as_u64(), out)
    };
    with_epochs(&[4]);
    for args in [&[][..], &["--epoch", "4"]] {
        let (code, epoch, out) = epoch_of(args);
        assert_eq!((code, epoch), (Some(0), Some(4)), "{out}");
    }
    let (code, _, out) = epoch_of(&["--epoch", "3"]);
    assert!(
        code == Some(2) && out.contains("the program has the epoch 4"),
        "{out}"
    );
    // A program without one takes no updates, so it is signed only if somebody says so.
    with_epochs(&[]);
    let (code, epoch, out) = epoch_of(&[]);
    assert!(
        (code, epoch) == (Some(1), None) && out.contains("takes no updates over the cable"),
        "{out}"
    );
    assert_eq!(epoch_of(&["--epoch", "0"]).1, Some(0));
    with_epochs(&[4, 4]);
    assert_eq!(epoch_of(&[]).1, Some(4));
    with_epochs(&[4, 5]);
    let (code, _, out) = epoch_of(&[]);
    assert!(
        code == Some(1) && out.contains("more than one security epoch"),
        "{out}"
    );

    let one_slot = {
        let layout = &auris_pack::layout::NANO;
        let mut program = vec![0; 24];
        program[..2].copy_from_slice(&[0xE9, 1]);
        program[4..8].copy_from_slice(&0x4008_0000u32.to_le_bytes());
        program.extend(0x3FFB_0000u32.to_le_bytes());
        program.extend(8u32.to_le_bytes());
        program.extend([7; 8]);
        let record = auris_pack::record(layout, "app", program.clone(), "0.1.0").unwrap();
        auris_pack::flash_image(layout, &[1; 64], &program, &record).unwrap()
    };
    fs::write(folder().join("nano.bin"), one_slot).unwrap();
    fs::write(folder().join("note.txt"), "mine").unwrap();
    let locked = folder().join("locked.txt");
    fs::write(&locked, "mine").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o200)).unwrap();
    let mut changed = flash_file(2);
    changed[LAYOUT.slot(Slot::A) as usize + 1000] ^= 1;
    fs::write(folder().join("changed.bin"), changed).unwrap();
    let lamp = ["--product", "lamp"];
    for (args, code, message) in [
        (
            &["--file", "nano.bin"][..],
            1,
            "the profile nano has room for one program only",
        ),
        (&["--file", "2.ota"], 1, "there is no whole program in it"),
        (
            &["--file", "changed.bin"],
            1,
            "there is no whole program in it",
        ),
        (&["--file", "none.bin"], 1, "cannot read none.bin"),
        (
            &["--file", "2.bin", "--out", "locked.txt", "--epoch", "2"],
            1,
            "cannot be read",
        ),
        (
            &["--file", "2.bin", "--out", "note.txt", "--epoch", "2"],
            1,
            "it is not a release",
        ),
        (
            &["--file", "2.bin", "--boards", "2,1"],
            2,
            "--boards 2,1 does not fit",
        ),
        (
            &["--file", "2.bin", "--epoch", "-1"],
            2,
            "--epoch needs a value",
        ),
        (
            &["--file", "2.bin", "--epoch", "x"],
            2,
            "--epoch x is not a number",
        ),
        (&["--file", "2.bin", "--locked"], 2, "does not go together"),
        (
            &["--file", "2.bin", "--key", "none.key"],
            1,
            "`auris ota key` makes one",
        ),
        (&[], 2, "there is no auris.toml"),
    ] {
        assert_ends(
            &run(&[&["ota", "sign"], args, &lamp].concat()),
            code,
            message,
        );
    }
    assert_ends(
        &run(&["ota", "sign", "--file", "2.bin"]),
        2,
        "--product is missing",
    );
    assert_eq!(release("note.txt"), b"mine");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(release("locked.txt"), b"mine");
    let mut install = in_folder(&["ota", "install"]);
    assert_ends(&install.output().unwrap(), 2, "the release is missing");
}
