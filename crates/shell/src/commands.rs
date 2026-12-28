//! The built-in commands, and what they ask the device.

use core::{
    fmt::{self, Write},
    ops::RangeInclusive,
};

use auris_crash::{Kind, Record};

use crate::{
    message::{Refusal, State},
    out::Out,
};

/// What the commands need to know and to change. The port to a chip does it.
pub trait Device {
    /// The version that runs. None if flash does not say it.
    fn version(&mut self) -> Option<([u16; 3], State)>;
    /// The time since the start, in microseconds.
    fn uptime(&mut self) -> u64;
    /// Calls `each` for every thread, with its number.
    fn threads(&mut self, each: &mut dyn FnMut(usize, Thread));
    /// The newest crash record with a lower sequence number than this.
    fn crash(&mut self, before: u32) -> Option<Record>;
    /// Gives a thread another priority, and returns its name.
    fn set_priority(&mut self, thread: u8, level: u8) -> Result<&'static str, NotChanged>;
    /// Switches the outputs off, as a panic does, and lets nothing else run from now on. Only sending
    /// still works, and [`restart`](Self::restart) comes next.
    fn stop(&mut self);
    /// Sends what is still in the send buffer, and restarts. On a chip, it never returns.
    fn restart(&mut self);
    /// How it sleeps. `None` for a program that does not.
    fn sleep(&mut self) -> Option<Sleep> {
        None
    }
    /// Calls `each` for everything that keeps the device awake, with how long it already does, and how long it
    /// should at most. Both in milliseconds, or 0 if there is no such time.
    fn locks(&mut self, _each: &mut dyn FnMut(&str, u32, u32)) {}
}

/// Times are in microseconds.
#[derive(Clone, Copy, Debug)]
pub enum Sleep {
    Light {
        times: u32,
        /// How many of them a pin ended.
        by_pins: u32,
        slept: u64,
        /// The longest that a deadline had to wait.
        latest: u32,
        /// How long before a deadline the chip wakes.
        margin: u32,
        /// The chip does not fall asleep.
        broken: bool,
    },
    Deep {
        /// Or 0.
        every: u64,
        /// Whether the time ended the last sleep, and which pins did. `None` if this start is no wake-up.
        woken: Option<(bool, u64)>,
    },
}

/// Why a thread keeps its priority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotChanged {
    NoThread,
    /// It belongs to the system, and not to the program.
    System,
}

pub struct Thread {
    pub name: &'static str,
    /// The one in force.
    pub priority: u8,
    pub activity: Activity,
    /// The most stack that it has ever used.
    pub stack_used: usize,
    pub stack_size: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Running,
    /// Has something to do, and waits for its turn.
    Ready,
    /// Waits for time or for an event.
    Waiting,
}

pub struct Command {
    pub name: &'static str,
    /// As the help shows them.
    pub arguments: &'static str,
    pub help: &'static str,
    /// What each argument can be. All of them are small numbers.
    numbers: &'static [RangeInclusive<u8>],
    run: fn(&mut Call, Numbers) -> Done,
}

/// The arguments of a command. Those that it does not take are 0.
type Numbers = [u8; 2];
type Done = Result<(), &'static str>;

/// What a command can use.
pub struct Call<'a, 'b> {
    /// That of the program.
    pub name: &'a str,
    pub device: &'a mut dyn Device,
    pub out: &'a mut Out<'b>,
    /// Everything else has stopped, and the device has to restart after the reply.
    pub restart: bool,
}

pub const BUILT_IN: [Command; 8] = [
    Command {
        name: "crashes",
        arguments: "",
        help: "Shows what the last crashes left behind",
        numbers: &[],
        run: crashes,
    },
    Command {
        name: "help",
        arguments: "",
        help: "Lists the commands",
        numbers: &[],
        run: help,
    },
    Command {
        name: "power",
        arguments: "",
        help: "Says how it sleeps, and what keeps it awake",
        numbers: &[],
        run: power,
    },
    Command {
        name: "priority",
        arguments: "<thread> <1 to 30>",
        help: "Changes the priority of a thread, until the restart",
        // The device knows which threads there are.
        numbers: &[0..=u8::MAX, 1..=30],
        run: priority,
    },
    Command {
        name: "restart",
        arguments: "",
        help: "Switches the outputs off, and restarts",
        numbers: &[],
        run: restart,
    },
    Command {
        name: "threads",
        arguments: "",
        help: "Lists the threads, and how deep their stacks went",
        numbers: &[],
        run: threads,
    },
    Command {
        name: "uptime",
        arguments: "",
        help: "Says how long the device has run",
        numbers: &[],
        run: uptime,
    },
    Command {
        name: "version",
        arguments: "",
        help: "Says which version runs, and if it is on trial",
        numbers: &[],
        run: version,
    },
];

/// A command with arguments that it takes.
pub struct Ready {
    command: &'static Command,
    numbers: Numbers,
}

impl Ready {
    pub fn run(&self, call: &mut Call) -> Done {
        (self.command.run)(call, self.numbers)
    }
}

/// The command that this line runs. Its name and its arguments have to be exact.
pub fn find(line: &str) -> Result<Ready, Refusal> {
    // As bytes, because searching in text takes more code.
    let mut words = line
        .as_bytes()
        .split(|&byte| byte == b' ')
        .filter(|word| !word.is_empty());
    let name = words.next().unwrap_or_default();
    let command = BUILT_IN
        .iter()
        .find(|c| c.name.as_bytes() == name)
        .ok_or(Refusal::Unknown)?;
    let mut numbers = [0; 2];
    for (place, range) in numbers.iter_mut().zip(command.numbers) {
        *place = words
            .next()
            .and_then(number)
            .filter(|number| range.contains(number))
            .ok_or(Refusal::Arguments)?;
    }
    match words.next() {
        None => Ok(Ready { command, numbers }),
        Some(_) => Err(Refusal::Arguments),
    }
}

/// Digits and nothing else, also no sign.
fn number(word: &[u8]) -> Option<u8> {
    word.iter().try_fold(0u8, |number, &byte| {
        let digit = byte.wrapping_sub(b'0');
        (digit < 10).then_some(())?;
        number.checked_mul(10)?.checked_add(digit)
    })
}

// `Out` takes everything, so writing to it never fails.

fn help(call: &mut Call, _: Numbers) -> Done {
    for command in &BUILT_IN {
        let Command {
            name, arguments, ..
        } = command;
        let _ = writeln!(call.out, "{name:<8} {arguments:<18}  {}", command.help);
    }
    Ok(())
}

fn threads(call: &mut Call, _: Numbers) -> Done {
    let out = &mut *call.out;
    let _ = writeln!(
        out,
        " #  NAME              PRIORITY  STATE    MOST STACK USED"
    );
    call.device.threads(&mut |number, thread| {
        let activity = match thread.activity {
            Activity::Running => "running",
            Activity::Ready => "ready",
            Activity::Waiting => "waiting",
        };
        let _ = writeln!(
            out,
            "{number:>2}  {:<16}  {:>8}  {activity:<7}  {} of {}",
            thread.name,
            thread.priority,
            Bytes(thread.stack_used),
            Bytes(thread.stack_size),
        );
    });
    Ok(())
}

/// With a comma for the thousands.
struct Bytes(usize);

impl fmt::Display for Bytes {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match (self.0 / 1000, self.0 % 1000) {
            (0, rest) => write!(f, "{rest}"),
            (thousands, rest) => write!(f, "{thousands},{rest:03}"),
        }
    }
}

fn version(call: &mut Call, _: Numbers) -> Done {
    let ([major, minor, patch], state) = call
        .device
        .version()
        .ok_or("flash does not say which version this is")?;
    let state = match state {
        State::Confirmed => ", confirmed",
        State::OnTrial => ", on trial",
        State::Unknown => "",
    };
    let _ = writeln!(call.out, "{} {major}.{minor}.{patch}{state}", call.name);
    Ok(())
}

fn power(call: &mut Call, _: Numbers) -> Done {
    let uptime = call.device.uptime();
    let out = &mut *call.out;
    let _ = out.write_str("sleep      ");
    match call.device.sleep() {
        None => {
            let _ = out.write_str("never. auris.toml has no [services.sleep]\n");
            return Ok(());
        }
        Some(Sleep::Light { broken: true, .. }) => {
            let _ = out.write_str("light, but the chip did not fall asleep, so it stays awake\n");
        }
        Some(Sleep::Light {
            times,
            by_pins,
            slept,
            latest,
            margin,
            broken: false,
        }) => {
            let _ = write!(out, "light, while all threads wait\nslept      ");
            time(out, slept);
            let _ = out.write_str(" of ");
            time(out, uptime);
            let _ = write!(
                out,
                ", {times} times\nwoken by   a pin {by_pins} times, otherwise the time\ndeadlines  at most "
            );
            milliseconds(out, latest);
            let _ = out.write_str(" late. It wakes ");
            milliseconds(out, margin);
            let _ = out.write_str(" before them\n");
        }
        Some(Sleep::Deep { every, woken }) => {
            let _ = out.write_str("deep, when the program asks for it");
            if every != 0 {
                let _ = out.write_str(", and wakes every ");
                time(out, every);
            }
            let _ = out.write_str("\nwoken by   ");
            match woken {
                None => {
                    let _ = out.write_str("nothing, this start is no wake-up");
                }
                Some((_, 0)) => {
                    let _ = out.write_str("the time");
                }
                Some((_, pins)) => {
                    let _ = out.write_str("GPIO");
                    for pin in (0..64).filter(|pin| pins >> pin & 1 != 0) {
                        let _ = write!(out, " {pin}");
                    }
                }
            }
            let _ = out.write_str("\n");
        }
    }
    let mut free = true;
    call.device.locks(&mut |name, held, limit| {
        free = false;
        let _ = out.write_str("awake for  ");
        visible(out, name);
        if limit != 0 {
            let too_long = if held > limit { ", TOO LONG" } else { "" };
            let (held, limit) = (held / 1000, limit.div_ceil(1000));
            let _ = write!(out, ", {held} s of {limit} s{too_long}");
        }
        let _ = out.write_str("\n");
    });
    if free {
        let _ = out.write_str("awake for  nothing\n");
    }
    Ok(())
}

fn milliseconds(out: &mut Out, us: u32) {
    let _ = write!(out, "{}.{:03} ms", us / 1000, us % 1000);
}

fn uptime(call: &mut Call, _: Numbers) -> Done {
    let us = call.device.uptime();
    time(call.out, us);
    let _ = call.out.write_str("\n");
    Ok(())
}

fn time(out: &mut Out, us: u64) {
    let seconds = (us / 1_000_000) as u32;
    let mut show = false;
    for (value, unit) in [
        (seconds / 86400, "d "),
        (seconds / 3600 % 24, "h "),
        (seconds / 60 % 60, "min "),
    ] {
        show |= value > 0;
        if show {
            let _ = write!(out, "{value} {unit}");
        }
    }
    let _ = write!(out, "{} s", seconds % 60);
}

fn crashes(call: &mut Call, _: Numbers) -> Done {
    let mut before = u32::MAX;
    while let Some(record) = call.device.crash(before) {
        crash(call.out, &record);
        before = record.sequence;
    }
    if before == u32::MAX {
        let _ = writeln!(call.out, "no crash records");
    }
    Ok(())
}

fn crash(out: &mut Out, record: &Record) {
    let _ = write!(out, "{}. {} in \"", record.sequence, record.kind.reason());
    visible(out, record.thread.as_str());
    let _ = out.write_str("\", ");
    if record.uptime_us == 0 {
        let _ = out.write_str("at an unknown time\n   ");
    } else {
        // The watchdog only knows when the system was still alive.
        if record.kind == Kind::Watchdog {
            let _ = out.write_str("later than ");
        }
        let seconds = (record.uptime_us / 1_000_000) as u32;
        let rest = (record.uptime_us % 1_000_000) as u32 / 1000;
        let _ = write!(out, "{seconds}.{rest:03} s after the start\n   ");
    }
    visible(out, record.message.as_str());
    let _ = out.write_str("\n");
    if let Some(address) = record.address {
        let _ = writeln!(out, "   at {address:#010x}");
    }
}

/// A message can hold anything that the program wrote, also what would steer a terminal.
fn visible(out: &mut Out, text: &str) {
    for c in text.chars() {
        let _ = out.write_char(if c.is_control() { ' ' } else { c });
    }
}

fn priority(call: &mut Call, [thread, level]: Numbers) -> Done {
    let name = call
        .device
        .set_priority(thread, level)
        .map_err(|why| match why {
            NotChanged::NoThread => "there is no thread with this number. Type threads to see them",
            NotChanged::System => "this thread belongs to the system, so its priority stays",
        })?;
    let _ = writeln!(
        call.out,
        "{name} has priority {level} until the next restart"
    );
    Ok(())
}

fn restart(call: &mut Call, _: Numbers) -> Done {
    match call.device.version() {
        Some((_, State::Confirmed)) => {}
        Some((_, State::OnTrial)) => {
            return Err(
                "this version is still on trial. A restart now would bring the old one back",
            );
        }
        Some((_, State::Unknown)) | None => {
            return Err(
                "flash does not say if this version is on trial, so a restart could bring back an old one",
            );
        }
    }
    call.device.stop();
    call.restart = true;
    let _ = writeln!(call.out, "the outputs are off, and the device restarts");
    Ok(())
}
