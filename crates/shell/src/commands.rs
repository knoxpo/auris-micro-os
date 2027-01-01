//! The built-in commands, and what they ask the device.

use core::{
    any::Any,
    fmt::{self, Write},
    ops::RangeInclusive,
};

use auris_crash::{Kind, Record};

use crate::{
    message::{Refusal, State},
    out::Out,
    program::{App, Argument, Arguments, Commands, Error, Result as Done, word},
    sleep::{time, visible},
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
    /// Says how it sleeps and what keeps it awake, with [`power`](crate::power), and what it knows about its
    /// battery. A device that never sleeps and has no battery leaves this as it is.
    fn power(&mut self, out: &mut dyn Write) -> fmt::Result {
        out.write_str(NEVER_SLEEPS)
    }
    /// Sets the time of day to this many milliseconds since 1970, and says what that changed. Only a device whose
    /// [`Groups`] have `time` needs it.
    fn set_time(&mut self, _millis: u64, _out: &mut dyn Write) -> Done {
        Ok(())
    }
}

/// What `power` says without sleep.
pub const NEVER_SLEEPS: &str = "sleep      never. auris.toml has no [services.sleep]\n";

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
    /// The processor time it has had, in microseconds.
    #[cfg(feature = "times")]
    pub ran: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Running,
    /// Has something to do, and waits for its turn.
    Ready,
    /// Waits for time or for an event.
    Waiting,
}

pub struct BuiltIn {
    pub name: &'static str,
    /// As the help shows them.
    pub arguments: &'static str,
    pub help: &'static str,
    /// What each argument can be. All of them are numbers.
    numbers: &'static [RangeInclusive<u64>],
    run: fn(&mut Call, Numbers) -> Done,
}

/// The arguments of a command. Those that it does not take are 0.
type Numbers = [u64; 2];

/// What a command can use.
pub struct Call<'a, 'b> {
    /// That of the program.
    pub name: &'a str,
    pub device: &'a mut dyn Device,
    pub out: &'a mut Out<'b>,
    /// Everything else has stopped, and the device has to restart after the reply.
    pub restart: &'a mut bool,
}

pub const HELP: &str = "help";

const CRASHES: BuiltIn = BuiltIn {
    name: "crashes",
    arguments: "",
    help: "Shows what the last crashes left behind",
    numbers: &[],
    run: crashes,
};
const LIST: BuiltIn = BuiltIn {
    name: HELP,
    arguments: "[app]",
    help: "Lists the commands, all or those of one app",
    numbers: &[],
    // The function `run` does it, because it needs the commands of the program.
    run: |_, _| Ok(()),
};
const POWER: BuiltIn = BuiltIn {
    name: "power",
    arguments: "",
    help: "Says how it sleeps, and what keeps it awake",
    numbers: &[],
    run: power,
};
const PRIORITY: BuiltIn = BuiltIn {
    name: "priority",
    arguments: "<thread> <1 to 30>",
    help: "Changes the priority of a thread, until the restart",
    // The device knows which threads there are.
    numbers: &[0..=u8::MAX as u64, 1..=30],
    run: priority,
};
const RESTART: BuiltIn = BuiltIn {
    name: "restart",
    arguments: "",
    help: "Switches the outputs off, and restarts",
    numbers: &[],
    run: restart,
};
const THREADS: BuiltIn = BuiltIn {
    name: "threads",
    arguments: "",
    help: "Lists the threads, and how deep their stacks went",
    numbers: &[],
    run: threads,
};
const ANY: RangeInclusive<u64> = 0..=u64::MAX;
const TIME: BuiltIn = BuiltIn {
    name: "time",
    arguments: "<milliseconds since 1970>",
    help: "Sets the time of day, as auris time set does",
    // The clock knows which times are possible, and says so.
    numbers: &[ANY],
    run: |call, [millis, _]| call.device.set_time(millis, call.out),
};
const UPTIME: BuiltIn = BuiltIn {
    name: "uptime",
    arguments: "",
    help: "Says how long the device has run",
    numbers: &[],
    run: uptime,
};
const VERSION: BuiltIn = BuiltIn {
    name: "version",
    arguments: "",
    help: "Says which version runs, and if it is on trial",
    numbers: &[],
    run: version,
};

/// All of them, by name.
pub const ALL: [BuiltIn; 9] = [
    CRASHES, LIST, POWER, PRIORITY, RESTART, THREADS, TIME, UPTIME, VERSION,
];
const LOOK: [BuiltIn; 6] = [CRASHES, LIST, POWER, THREADS, UPTIME, VERSION];
const LOOK_AND_CONTROL: [BuiltIn; 8] = [
    CRASHES, LIST, POWER, PRIORITY, RESTART, THREADS, UPTIME, VERSION,
];
const LOOK_AND_TIME: [BuiltIn; 7] = [CRASHES, LIST, POWER, THREADS, TIME, UPTIME, VERSION];

/// The built-in commands that a shell has. The program holds no code of the others.
#[derive(Clone, Copy)]
pub struct Groups(pub(crate) &'static [BuiltIn]);

impl Groups {
    /// `help`, `version`, `uptime`, `threads`, `crashes` and `power`. They change nothing.
    pub const LOOK: Self = Self(&LOOK);
    /// Also `restart` and `priority`.
    pub const LOOK_AND_CONTROL: Self = Self(&LOOK_AND_CONTROL);
    /// `LOOK` and `time`, for a [`SignedShell`](crate::SignedShell) in a program with a clock. An open shell
    /// gets the time without a command.
    pub const LOOK_AND_TIME: Self = Self(&LOOK_AND_TIME);
    /// All of them.
    pub const ALL: Self = Self(&ALL);
}

/// Runs the command of this line. If its name or its arguments are not exact, nothing runs.
pub fn run(
    line: &str,
    cx: &dyn Any,
    built_in: &[BuiltIn],
    commands: &Commands,
    call: &mut Call,
) -> Result<Done, Refusal> {
    // As bytes, because searching in text takes more code.
    let mut rest = line.as_bytes();
    let first = word(&mut rest).unwrap_or_default();
    let Some(command) = built_in.iter().find(|c| c.name.as_bytes() == first) else {
        let command = commands.find(first, &mut rest).ok_or(Refusal::Unknown)?;
        let arguments = Arguments::new(rest, call.out);
        return (command.run)(cx, arguments).ok_or(Refusal::Arguments);
    };
    let mut numbers = [0; 2];
    let mut app = None;
    if command.name == HELP
        && let Some(name) = word(&mut rest)
    {
        app = Some(commands.app(name).ok_or(Refusal::Arguments)?);
    }
    for (place, range) in numbers.iter_mut().zip(command.numbers) {
        *place = word(&mut rest)
            .and_then(u64::read)
            .filter(|number| range.contains(number))
            .ok_or(Refusal::Arguments)?;
    }
    if word(&mut rest).is_some() {
        return Err(Refusal::Arguments);
    }
    call.out.start();
    if command.name == HELP {
        help(built_in, commands, app, call.out);
    }
    Ok((command.run)(call, numbers))
}

// `Out` takes everything, so writing to it never fails.

fn help(built_in: &[BuiltIn], commands: &Commands, app: Option<&App>, out: &mut Out) {
    if let Some(app) = app {
        for c in app.commands {
            describe(out, ["", c.name, c.arguments], c.help);
        }
        return;
    }
    for c in built_in {
        describe(out, ["", c.name, c.arguments], c.help);
    }
    for app in commands.apps {
        for c in app.commands {
            describe(out, [app.name, c.name, c.arguments], c.help);
        }
    }
}

fn describe(out: &mut Out, call: [&str; 3], help: &str) {
    let mut width = 0;
    for part in call.into_iter().filter(|part| !part.is_empty()) {
        let _ = out.write_str(part);
        let _ = out.write_str(" ");
        width += part.len() + 1;
    }
    for _ in width..28 {
        let _ = out.write_str(" ");
    }
    let _ = out.write_str(" ");
    let _ = out.write_str(help);
    let _ = out.write_str("\n");
}

#[cfg(not(feature = "times"))]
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

/// The same with the processor time of each thread, and then the time that they all share.
#[cfg(feature = "times")]
fn threads(call: &mut Call, _: Numbers) -> Done {
    let out = &mut *call.out;
    let _ = writeln!(
        out,
        " #  NAME              PRIORITY  STATE    PROCESSOR TIME  MOST STACK USED"
    );
    call.device.threads(&mut |number, thread| {
        let activity = match thread.activity {
            Activity::Running => "running",
            Activity::Ready => "ready",
            Activity::Waiting => "waiting",
        };
        let _ = writeln!(
            out,
            "{number:>2}  {:<16}  {:>8}  {activity:<7}  {:>8}.{:03} s      {} of {}",
            thread.name,
            thread.priority,
            (thread.ran / 1_000_000) as u32,
            (thread.ran % 1_000_000) as u32 / 1000,
            Bytes(thread.stack_used),
            Bytes(thread.stack_size),
        );
    });
    let up = call.device.uptime();
    let _ = writeln!(
        out,
        "since the start: {}.{:03} s",
        (up / 1_000_000) as u32,
        (up % 1_000_000) as u32 / 1000
    );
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
        .ok_or(Error("flash does not say which version this is"))?;
    let state = match state {
        State::Confirmed => ", confirmed",
        State::OnTrial => ", on trial",
        State::Unknown => "",
    };
    let _ = writeln!(call.out, "{} {major}.{minor}.{patch}{state}", call.name);
    Ok(())
}

fn power(call: &mut Call, _: Numbers) -> Done {
    let _ = call.device.power(call.out);
    Ok(())
}

fn uptime(call: &mut Call, _: Numbers) -> Done {
    let us = call.device.uptime();
    let _ = time(call.out, us);
    let _ = call.out.write_str("\n");
    Ok(())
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
    let _ = visible(out, record.thread.as_str());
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
    let _ = visible(out, record.message.as_str());
    let _ = out.write_str("\n");
    if let Some(address) = record.address {
        let _ = writeln!(out, "   at {address:#010x}");
    }
}

fn priority(call: &mut Call, [thread, level]: Numbers) -> Done {
    // `PRIORITY` has the ranges, so nothing is cut off.
    let (thread, level) = (thread as u8, level as u8);
    let name = call.device.set_priority(thread, level).map_err(|why| {
        Error(match why {
            NotChanged::NoThread => "there is no thread with this number. Type threads to see them",
            NotChanged::System => "this thread belongs to the system, so its priority stays",
        })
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
            return Err(Error(
                "this version is still on trial. A restart now would bring the old one back",
            ));
        }
        Some((_, State::Unknown)) | None => {
            return Err(Error(
                "flash does not say if this version is on trial, so a restart could bring back an old one",
            ));
        }
    }
    call.device.stop();
    *call.restart = true;
    let _ = writeln!(call.out, "the outputs are off, and the device restarts");
    Ok(())
}
