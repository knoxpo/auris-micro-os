//! The time of day: `auris time`, and the time that other commands give to a device by themselves.
//!
//! **A device asks for the time first,** when its program starts and when somebody opens its shell. So a program
//! that has no clock never gets a frame that it did not ask for. Only `auris time set` and `auris flash` send it
//! unasked, and `auris flash` knows what it has just written.
//!
//! The shell of a release never asks. It takes the time only as a signed command, from `auris time set`.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use auris_clock::{Answer, MAX_ANSWER, REFUSED, Utc, What, Zone, request};
use auris_link::{Frame, Receiver, encode};
use auris_shell::{MAX_FRAME, Refusal, Reply, Request, SIGNED_BUFFER};

use crate::{
    commands::Options,
    frames::{Piece, Splitter},
    monitor::{self, STOP},
    output::{Failure, object, print_error, string},
    port,
    serial::{self, Serial},
    shell,
};

/// How often to look for an answer.
const PAUSE: Duration = Duration::from_millis(5);
/// How often to send it, and how long to wait each time. A device in light sleep loses the first one.
const TRIES: u32 = 5;
const WAIT: Duration = Duration::from_millis(1000);

fn now() -> Utc {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    Utc::from_millis(since.map_or(0, |time| time.as_millis() as u64))
}

/// Whether the device asks for the time with this.
pub fn is_wanted(frame: &Frame) -> bool {
    Answer::read(frame).is_some_and(|answer| answer.what == What::Wants)
}

/// Whether this is about the time at all.
pub fn is_answer(frame: &Frame) -> bool {
    Answer::read(frame).is_some()
}

/// Sends the time of this computer once.
pub fn send(serial: &mut Serial, number: u16) -> io::Result<()> {
    let mut buffer = [0; MAX_ANSWER];
    let bytes = request(&mut buffer, number, now()).expect("the buffer is long enough");
    serial.write(bytes)
}

/// Asks whether there is a shell, and of which kind.
fn look_for_shell(serial: &mut Serial, number: u16) -> io::Result<()> {
    // Nobody signs in to this session, and the next one ends it.
    let request = Request::Open {
        session: std::process::id(),
    };
    let mut buffer = [0; SIGNED_BUFFER];
    let bytes = encode(&mut buffer, request.kind(), number, |to| request.write(to));
    serial.write(bytes.expect("the buffer is long enough"))
}

/// Who answered.
enum Found {
    Clock(Answer),
    /// A shell that runs only what is signed.
    Locked,
}

/// The answer in what was between two zero bytes.
fn answer(bytes: &[u8]) -> Option<(u16, Found)> {
    let mut receiver = Receiver::<{ MAX_FRAME + 2 }>::new();
    bytes.iter().for_each(|&byte| _ = receiver.take(byte));
    let frame = receiver.take(0)?;
    let found = match Answer::read(&frame) {
        Some(answer) if answer.what == What::Wants => return None,
        Some(answer) => Found::Clock(answer),
        None => match Reply::read(&frame)? {
            // Only such a shell needs random numbers. Signing in then says what is missing.
            Reply::Locked { .. } | Reply::Refused(Refusal::NoRandom) => Found::Locked,
            _ => return None,
        },
    };
    Some((frame.number, found))
}

/// Sends the time until the device says what it did with it. `None` if it never does. With `or_shell`, it also ends
/// if the device has a shell that wants a signature.
fn offer(port: &Path, or_shell: bool) -> Result<Option<Found>, Failure> {
    let failed = |e: io::Error| monitor::lost(port, &e);
    let mut serial = Serial::open(port)?;
    serial.release().map_err(failed)?;
    let mut splitter = Splitter::default();
    let mut bytes = [0; 4096];
    // The answer to an earlier `auris` can still arrive.
    let first = std::process::id() as u16;
    for number in (0..TRIES).map(|turn| first.wrapping_add(turn as u16)) {
        send(&mut serial, number).map_err(failed)?;
        if or_shell {
            look_for_shell(&mut serial, number).map_err(failed)?;
        }
        let sent = Instant::now();
        while sent.elapsed() < WAIT {
            if STOP.load(Ordering::Relaxed) {
                return Err(Failure::interrupted(
                    "stopped by Ctrl-C. The device may have the time or not",
                ));
            }
            let count = serial.read(&mut bytes).map_err(failed)?;
            let mut pieces = Vec::new();
            splitter.take(&bytes[..count], &mut pieces);
            for piece in pieces {
                if let Piece::Frame(frame) = piece
                    && let Some((number, found)) = answer(&frame)
                    && number.wrapping_sub(first) < TRIES as u16
                {
                    return Ok(Some(found));
                }
            }
            if count == 0 {
                sleep(PAUSE);
            }
        }
    }
    Ok(None)
}

/// The board has just restarted with a program that takes the time. If this does not work, the board is written
/// all the same.
pub fn after_flash(port: &Path) {
    let problem = match offer(port, false) {
        Ok(Some(Found::Clock(answer))) if answer.what != What::Refused => return,
        Ok(Some(Found::Clock(_))) => {
            "it refuses the time of this computer, which is before 2026 or after 2099".into()
        }
        Ok(Some(Found::Locked) | None) => "it did not answer".into(),
        Err(problem) => problem.message().to_owned(),
    };
    print_error(&format!(
        "warning: the device does not have the time, because {problem}. `auris time set` tries it again"
    ));
}

/// Gives the time to the shell of a release, with a signature.
fn sign(port: &Path, key: Option<PathBuf>) -> Result<Answer, Failure> {
    let refused = Answer {
        what: What::Refused,
        before: None,
        now: None,
        within_ms: 0,
    };
    // As late as possible, because the time gets older on its way.
    let line = || format!("time {}", now().as_millis());
    match shell::run_signed(port, key, line) {
        Ok(Some(text)) => Answer::parse(&text).ok_or_else(|| {
            Failure::device(
                "the device took the time, and its answer got lost. `auris inspect power` shows its time",
            )
        }),
        Ok(None) => Err(Failure::failed(format!(
            "the program on {} has no clock. It needs [services.clock] in auris.toml, and a build with this version of Auris",
            port.display()
        ))),
        Err(problem) if problem.message() == REFUSED => Ok(refused),
        Err(problem) => Err(problem),
    }
}

/// `auris time set`.
pub fn set(options: &Options, json: bool) -> Result<String, Failure> {
    let port = match options.value("--port") {
        None => port::ask(),
        port => port::choose(port),
    }?;
    port::check_free(&port)?;
    serial::on_ctrl_c(&STOP);
    let port = &port;
    let answer = match offer(port, true)? {
        Some(Found::Clock(answer)) => answer,
        Some(Found::Locked) => sign(port, options.value("--key").map(Into::into))?,
        None => {
            return Err(Failure::device(format!(
                "no clock answers on {}. The program needs [services.clock] in auris.toml, and the shell or a thread that calls `clock::over_cable`. Or the device is asleep: wake it, and try again",
                port.display()
            )));
        }
    };
    let time = |utc: Option<Utc>| utc.map_or("no time".into(), |utc| utc.to_string());
    let (before, now) = (time(answer.before), time(answer.now));
    let text = match answer.what {
        What::First | What::Wants => format!("The device had no time. Now it is {now}"),
        What::Corrected => format!(
            "Corrected the time by {}. Now it is {now}",
            difference(&answer)
        ),
        What::Kept => format!("The device already has the right time, {now}, and keeps it"),
        What::Jumped => format!(
            "The device was wrong by {}. It said {before}, and now it is {now}",
            difference(&answer)
        ),
        What::Refused => {
            return Err(Failure::failed(format!(
                "the device refuses the time of this computer, {}, because it is before 2026 or after 2099. Set the clock of this computer",
                self::now()
            )));
        }
    };
    if !json {
        // Rounded up, because it is a limit.
        let within = answer.within_ms.div_ceil(1000);
        return Ok(format!("{text}. It is right within {within} s"));
    }
    let millis = |utc: Option<Utc>| utc.map_or("null".into(), |utc| utc.as_millis().to_string());
    Ok(object(&[
        ("ok", "true".into()),
        ("port", string(&port.display().to_string())),
        ("what", string(answer.what.name())),
        ("before_ms", millis(answer.before)),
        ("now_ms", millis(answer.now)),
        ("within_ms", answer.within_ms.to_string()),
    ]))
}

/// Between the time before and the time now.
fn difference(answer: &Answer) -> String {
    let [before, now] = [answer.before, answer.now].map(|utc| utc.map_or(0, Utc::as_millis));
    let ms = now.abs_diff(before);
    // Rounded, or two hours less a millisecond would be 119 minutes.
    match (ms + 500) / 1000 {
        0..10 => format!("{}.{:03} s", ms / 1000, ms % 1000),
        seconds @ 10..120 => format!("{seconds} s"),
        seconds @ 120..7170 => format!("{} min", (seconds + 30) / 60),
        seconds @ 7170..171_000 => format!("{} h", (seconds + 1800) / 3600),
        seconds => format!("{} days", (seconds + 43_200) / 86_400),
    }
}

/// Where systems have the database of time zones.
const DATABASE: &str = "/usr/share/zoneinfo";
/// A link into the database, for the place of this computer.
const HERE: &str = "/etc/localtime";

/// `auris time zone`.
pub fn zone(options: &Options, json: bool) -> Result<String, Failure> {
    let place = match &options.word {
        Some(place) => place.clone(),
        None => here().ok_or_else(|| {
            Failure::failed(
                "this computer does not say its time zone. Name a place, such as `auris time zone Europe/Berlin`",
            )
        })?,
    };
    let good = |c: char| c.is_ascii_alphanumeric() || "/_-+".contains(c);
    if !place.chars().all(good) || place.split('/').any(str::is_empty) {
        return Err(Failure::usage(format!(
            "{place:?} is not the name of a place. They look like Europe/Berlin"
        )));
    }
    if !Path::new(DATABASE).is_dir() {
        return Err(Failure::failed(format!(
            "this computer has no database of time zones in {DATABASE}. The page about the time of day has the lines of some places"
        )));
    }
    let bytes = fs::read(Path::new(DATABASE).join(&place)).map_err(|_| {
        Failure::usage(format!(
            "there is no time zone {place}. {DATABASE} has their names, such as Europe/Berlin or America/New_York"
        ))
    })?;
    let Some(rules) = Rules::read(&bytes) else {
        return Err(Failure::failed(format!(
            "the file of {place} in {DATABASE} has no line for the time zone"
        )));
    };
    let zone = Zone::parse(rules.line).map_err(|why| {
        Failure::failed(format!(
            "the line of {place} is {:?}, and a device cannot use it: {why}",
            rules.line
        ))
    })?;
    let now = now();
    let wrong = rules.first_mistake(&zone, now);
    let (line, local) = (rules.line, zone.local(now));
    if json {
        let wrong = wrong.map_or("null".into(), |utc| utc.as_millis().to_string());
        return Ok(object(&[
            ("ok", "true".into()),
            ("place", string(&place)),
            ("time_zone", string(line)),
            ("wrong_from_ms", wrong),
        ]));
    }
    if let Some(utc) = wrong {
        print_error(&format!(
            "warning: this line cannot say all the rules of {place}, for example because they follow the moon. It is wrong for some time from {utc} on"
        ));
    }
    print_error(&format!("With this line, it is {local} in {place} now:"));
    Ok(format!("[services.clock]\ntime_zone = {}", string(line)))
}

fn here() -> Option<String> {
    let target: PathBuf = fs::canonicalize(HERE)
        .ok()
        .filter(|path| path.starts_with(DATABASE))
        .or_else(|| fs::read_link(HERE).ok())?;
    let target = target.to_str()?;
    let (_, place) = target.split_once("zoneinfo/")?;
    Some(place.to_owned())
}

/// What a file of the database says about the time from now on.
struct Rules<'a> {
    /// In the POSIX form. It counts after the last change in the table.
    line: &'a str,
    /// When the clock changes, in seconds since 1970, and how far it is from UTC then.
    changes: Vec<(i64, i32)>,
}

impl<'a> Rules<'a> {
    /// The file has a table with old 32-bit numbers, then the same with 64 bits, and then the line. RFC 9636
    /// describes it.
    fn read(bytes: &'a [u8]) -> Option<Self> {
        let old = Table::read(bytes, 4)?;
        let new = Table::read(bytes.get(old.length..)?, 8)?;
        let rest = bytes.get(old.length + new.length..)?;
        let line = rest.strip_prefix(b"\n")?.strip_suffix(b"\n")?;
        Some(Self {
            line: std::str::from_utf8(line)
                .ok()
                .filter(|line| !line.is_empty())?,
            changes: new.changes,
        })
    }

    /// The first time after `now` at which the line says something else than the table.
    fn first_mistake(&self, zone: &Zone, now: Utc) -> Option<Utc> {
        let ahead = self.changes.iter().filter_map(|&(at, offset)| {
            let utc = Utc::from_millis(u64::try_from(at).ok()? * 1000);
            (utc > now && zone.offset(utc) != offset).then_some(utc)
        });
        ahead.min()
    }
}

struct Table {
    length: usize,
    changes: Vec<(i64, i32)>,
}

impl Table {
    /// `wide` is how many bytes a time has.
    fn read(bytes: &[u8], wide: usize) -> Option<Self> {
        const HEAD: usize = 44;
        let number = |at: usize, wide: usize| {
            let bytes = bytes.get(at..at + wide)?;
            let first = if bytes[0] >= 128 { -1 } else { 0 };
            Some(
                bytes
                    .iter()
                    .fold(first, |all: i64, &b| all << 8 | i64::from(b)),
            )
        };
        if !bytes.starts_with(b"TZif") || *bytes.get(4)? < b'2' {
            return None;
        }
        let mut counts = [0; 6];
        for (count, at) in counts.iter_mut().zip((20..).step_by(4)) {
            // No file has more than some thousand of anything.
            *count = usize::try_from(number(at, 4)?)
                .ok()
                .filter(|n| *n < 1 << 20)?;
        }
        let [marks, more_marks, leaps, times, types, names] = counts;
        let kinds = HEAD + times * wide;
        let offsets = kinds + times;
        let changes = (0..times).map(|i| {
            let kind = usize::from(*bytes.get(kinds + i)?);
            let offset = number(offsets + 6 * kind, 4)?;
            Some((number(HEAD + i * wide, wide)?, offset as i32))
        });
        Some(Self {
            changes: changes.collect::<Option<_>>()?,
            length: offsets + 6 * types + names + leaps * (wide + 4) + marks + more_marks,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two tables with one change in 2030 to this offset, and a line.
    fn file(line: &str, offset: i32) -> Vec<u8> {
        let mut file = Vec::new();
        for wide in [4, 8] {
            file.extend(b"TZif2");
            file.extend([0; 15]);
            for count in [0u32, 0, 0, 1, 2, 4] {
                file.extend(count.to_be_bytes());
            }
            file.extend(&1_900_000_000i64.to_be_bytes()[8 - wide..]);
            file.push(1);
            for offset in [0, offset] {
                file.extend(offset.to_be_bytes());
                file.extend([0, 0]);
            }
            file.extend(b"AAA\0");
        }
        file.extend(format!("\n{line}\n").bytes());
        file
    }

    #[test]
    fn a_file_of_the_database_gives_its_line() {
        let now = Utc::from_millis(1_800_000_000_000);
        for (offset, is_right) in [(7200, true), (3600, false), (-7200, false)] {
            let file = file("AAA-2", offset);
            let rules = Rules::read(&file).unwrap();
            assert_eq!(rules.line, "AAA-2");
            assert_eq!(rules.changes, [(1_900_000_000, offset)]);
            let zone = Zone::parse(rules.line).unwrap();
            let expected = (!is_right).then(|| Utc::from_millis(1_900_000_000_000));
            assert_eq!(rules.first_mistake(&zone, now), expected);
            // What is over does not matter.
            let later = Utc::from_millis(1_900_000_000_001);
            assert_eq!(rules.first_mistake(&zone, later), None);
            for length in 0..file.len() {
                let _ = Rules::read(&file[..length]);
            }
        }
        assert!(Rules::read(&file("", 0)).is_none());
    }

    #[test]
    fn a_difference_is_short() {
        for (ms, expected) in [
            (0, "0.000 s"),
            (1_250, "1.250 s"),
            (61_000, "61 s"),
            (600_000, "10 min"),
            (7_199_999, "2 h"),
            (90_000_000, "25 h"),
            (4_319_999_000, "50 days"),
            (864_000_000, "10 days"),
        ] {
            let answer = Answer {
                what: What::Jumped,
                before: Some(Utc::from_millis(1 + ms)),
                now: Some(Utc::from_millis(1)),
                within_ms: 0,
            };
            assert_eq!(difference(&answer), expected);
        }
    }
}
