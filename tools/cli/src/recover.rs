//! `auris ota recover`: sends a program to a bootloader that found none it can start.
//! `auris_boot::recovery` has the messages and the device's side.

use std::{
    io,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    thread::sleep,
    time::{Duration, Instant},
};

use auris_boot::{
    IMAGE_RECORD_LEN, ImageRecord, Slot, crc32,
    recovery::{MAX_REQUEST, PART, Reason, Reply, Request},
};
use auris_link::{Receiver, encode, room};
use auris_pack::layout;

use crate::{
    build::{self, Image, Wanted},
    commands::Options,
    monitor::{self, STOP},
    output::{self, Failure, object, string},
    port, project,
    serial::{self, Serial},
    ui,
};

/// How often to look for a reply.
const PAUSE: Duration = Duration::from_millis(2);
/// A bootloader without a computer restarts every 9 s, and then checks the slots before it listens.
const FIND: (u32, Duration) = (30, Duration::from_millis(500));
/// How often each request is sent, and how long to wait for its reply. If the device restarts in
/// between, this is long enough for it to listen again.
const STEP: (u32, Duration) = (10, Duration::from_millis(1500));
/// The device reads the whole program back.
const FINISH: (u32, Duration) = (3, Duration::from_millis(6000));
/// How often the device may restart without getting any further.
const RESTARTS: u32 = 5;

/// Returns what to print.
pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let (here, locked) = (project::here()?, options.has("--locked"));
    match options.has("--no-build") {
        true => project::find(&here)?,
        false => project::find_to_build(&here, locked, options.has("--release"))?,
    };
    let port = match options.value("--port") {
        None => port::ask()?,
        port => port::choose(port)?,
    };
    // Before the build, which takes longer than finding this out.
    port::check_free(&port)?;
    let locked = options.has("--locked");
    let release = options.has("--release");
    let image = if options.has("--no-build") {
        build::existing(locked, release)?
    } else {
        let (image, text, _) = build::build(Wanted {
            locked,
            release,
            ..Wanted::default()
        })?;
        if !json {
            output::print(&ui::result(&text));
        }
        image
    };
    let (record, program) = parts(&image)?;

    port::check_free(&port)?;
    serial::on_ctrl_c(&STOP);
    let begin = Instant::now();
    let mut line = Line::open(&port)?;
    let bootloader = line.find(&image)?;
    let sent = line.send(&record, program)?;
    ui::took("Sent", begin.elapsed());

    let (name, version) = (&image.name, &image.version);
    if json {
        return Ok(object(&[
            ("ok", "true".into()),
            ("name", string(name)),
            ("version", string(version)),
            ("port", string(&port.display().to_string())),
            ("bootloader", bootloader.to_string()),
            ("image_bytes", program.len().to_string()),
            ("sent_bytes", sent.to_string()),
        ]));
    }
    Ok(ui::result(&format!(
        "Recovered the device on {} with {name} {version}\n  sent     {} KiB, for a program of {} KiB\n  checked  against damage. The bootloader checks a signature only if signed start is on\n  starts   now. See it with `auris monitor`",
        port.display(),
        sent.div_ceil(1024),
        program.len().div_ceil(1024),
    )))
}

/// The record and the program in a build.
fn parts(image: &Image) -> Result<(ImageRecord, &[u8]), Failure> {
    let layout = &image.layout.boot;
    let at = layout.image_record(Slot::A) as usize;
    let bytes = image.flash.get(at..at + IMAGE_RECORD_LEN);
    let bytes: Option<&[u8; IMAGE_RECORD_LEN]> = bytes.and_then(|b| b.try_into().ok());
    let record = bytes.and_then(ImageRecord::from_bytes);
    let program = record.and_then(|record| {
        let start = layout.slot(Slot::A) as usize;
        let program = image.flash.get(start..start + record.length as usize)?;
        Some((record, program))
    });
    program.ok_or_else(|| Failure::failed("the build holds no program. Build it again"))
}

struct Line {
    serial: Serial,
    port: PathBuf,
    number: u16,
    receiver: Receiver<256>,
}

impl Line {
    fn open(port: &Path) -> Result<Self, Failure> {
        let serial = Serial::open(port)?;
        serial.release().map_err(|e| monitor::lost(port, &e))?;
        // Replies to an earlier `auris` may still arrive, so the numbers do not start the same.
        let now = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
        Ok(Self {
            serial,
            port: port.to_owned(),
            number: now.subsec_micros() as u16,
            receiver: Receiver::new(),
        })
    }

    /// Waits for the bootloader, makes sure that the program is for it, and returns its number.
    fn find(&mut self, image: &Image) -> Result<u32, Failure> {
        let _busy = ui::Busy::new("Waiting for the bootloader");
        let (bootloader, target) = match self.ask(&Request::Hello, FIND)? {
            Some(Reply::Waiting {
                bootloader, target, ..
            }) => (bootloader, target),
            Some(_) => return Err(self.strange()),
            None => {
                return Err(Failure::device(format!(
                    "no bootloader on {} waits for a program. It does so only if no program on the device can start. Otherwise use `auris flash`, which also helps if the bootloader itself is missing or older than this command",
                    self.port.display()
                )));
            }
        };
        if target == image.layout.boot.target {
            return Ok(bootloader);
        }
        let known = layout::ALL.iter().find(|l| l.boot.target == target);
        Err(Failure::failed(format!(
            "the device has the flash layout {}, but this project is built for {}. Change the profile in auris.toml, or write everything with `auris flash`",
            known.map_or("of an unknown profile", |l| l.name),
            image.layout.name
        )))
    }

    /// Sends what is not there yet, and returns how many bytes that were. After a restart in the
    /// middle of a sector, its bytes go out again and count again.
    fn send(&mut self, record: &ImageRecord, program: &[u8]) -> Result<usize, Failure> {
        let progress = ui::Progress::new(program.len() as u64);
        let (mut sent, mut best, mut restarts) = (0, 0, 0);
        loop {
            let done = self.send_once(record, program, |at, new| {
                sent += new;
                if at > best {
                    (best, restarts) = (at, 0);
                }
                progress.show(at as u64);
            });
            match done {
                Ok(()) => return Ok(sent),
                // It has restarted. What it has stays there.
                Err(Stop::NotBegun) if restarts < RESTARTS => restarts += 1,
                Err(Stop::NotBegun) => {
                    return Err(Failure::device(
                        "the device restarts again and again. Check its power and the cable",
                    )
                    .with_hint(AGAIN));
                }
                Err(Stop::Failed(failure)) => return Err(failure),
            }
        }
    }

    /// `show` gets how far it is, and how many bytes were sent for that.
    fn send_once(
        &mut self,
        record: &ImageRecord,
        program: &[u8],
        mut show: impl FnMut(usize, usize),
    ) -> Result<(), Stop> {
        self.step(&Request::Begin(*record), STEP)?;
        let sector_size = layout::MICRO.boot.sector_size as usize;
        for (i, sector) in program.chunks(sector_size).enumerate() {
            let start = i * sector_size;
            let same = Request::Compare {
                offset: start as u32,
                crc: crc32(sector),
            };
            if self.step(&same, STEP)? == Reply::Good {
                show(start + sector.len(), 0);
                continue;
            }
            let mut offset = start;
            for data in sector.chunks(PART) {
                let part = Request::Part {
                    offset: offset as u32,
                    data,
                };
                self.step(&part, STEP)?;
                offset += data.len();
                show(offset, data.len());
            }
        }
        self.step(&Request::Finish, FINISH)?;
        Ok(())
    }

    /// One request that the device has to agree to.
    fn step(&mut self, request: &Request, times: (u32, Duration)) -> Result<Reply, Stop> {
        let expected = |reply: &Reply| match request {
            Request::Compare { .. } => matches!(reply, Reply::Good | Reply::Differs),
            Request::Finish => *reply == Reply::Starts,
            _ => *reply == Reply::Good,
        };
        match self.ask(request, times)? {
            Some(reply) if expected(&reply) => Ok(reply),
            Some(Reply::Refused(Reason::NotBegun)) => Err(Stop::NotBegun),
            Some(Reply::Refused(reason)) => Err(refused(reason).into()),
            Some(_) => Err(self.strange().into()),
            None if *request == Request::Finish => Err(Failure::device(
                "the device has the whole program, but its last answer is missing. See with `auris monitor` whether the program runs. If not, run the same command again",
            )
            .into()),
            None => Err(Failure::device(format!(
                "the device on {} does not answer any more. Check the cable",
                self.port.display()
            ))
            .with_hint(AGAIN)
            .into()),
        }
    }

    /// Sends a request until its reply comes. None if none came.
    fn ask(
        &mut self,
        request: &Request,
        (tries, wait): (u32, Duration),
    ) -> Result<Option<Reply>, Failure> {
        self.number = self.number.wrapping_add(1);
        let mut buffer = [0; room(MAX_REQUEST)];
        let bytes = encode(&mut buffer, request.kind(), self.number, |to| {
            request.write(&mut |bytes| to.put(bytes))
        })
        .expect("no request is longer");
        let port = &self.port;
        let lost = |e: io::Error| monitor::lost(port, &e);
        for _ in 0..tries {
            self.serial.write(bytes).map_err(lost)?;
            let sent = Instant::now();
            while sent.elapsed() < wait {
                if STOP.load(Ordering::Relaxed) {
                    return Err(Failure::failed("stopped by Ctrl-C").with_hint(AGAIN));
                }
                let mut bytes = [0; 4096];
                let count = self.serial.read(&mut bytes).map_err(lost)?;
                if count == 0 {
                    sleep(PAUSE);
                }
                for &byte in &bytes[..count] {
                    // Everything else is text of the bootloader, or late.
                    if let Some(frame) = self.receiver.take(byte)
                        && frame.number == self.number
                        && let Some(reply) = Reply::read(frame.kind, frame.message)
                    {
                        return Ok(Some(reply));
                    }
                }
            }
        }
        Ok(None)
    }

    fn strange(&self) -> Failure {
        Failure::device(format!(
            "the bootloader on {} answers in a way that this version of `auris` does not know",
            self.port.display()
        ))
    }
}

const AGAIN: &str = "Run the same command again, and it goes on where it stopped";

enum Stop {
    /// The device does not know what it was sent before.
    NotBegun,
    Failed(Failure),
}

impl From<Failure> for Stop {
    fn from(failure: Failure) -> Self {
        Self::Failed(failure)
    }
}

fn refused(reason: Reason) -> Failure {
    let why = match reason {
        Reason::Record => "the description of the program is damaged",
        Reason::Target => "the program is for another profile, flash size or chip",
        Reason::TooLarge => "the program is too large for a slot",
        Reason::NotBegun => "it forgets the program each time",
        Reason::Part => "it cannot use a part of this length",
        Reason::Flash => "its flash cannot be read, or does not keep what is written",
        Reason::WrongImage => {
            "what it has is not the program that was sent. Run the same command again"
        }
        Reason::NotSigned => {
            "signed start is on there, and the program is not signed with the start key of the device. A program with an open shell is only signed with `--release`. Send it from the computer that has this key, or turn signed start off with `auris flash --signed-start off`"
        }
    };
    Failure::failed(format!("the bootloader refused the program: {why}"))
}
