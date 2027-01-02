//! Plays the phone against a device with the example `connect`. **A test tool, and no app.** It has the public label code
//! of that example in its source, so it is of no use for any other device.
//!
//! `auris-phone <bridge> [arguments]` starts the program that has the radio, and talks with it in [`auris_phone::lines`].
//! It asks for the button BOOT with lines that start with `@`, which `scripts/mac_phone.py` answers.
//! `auris-phone --stand-in <bridge> [arguments]` is for a simulated device, which has the button itself.
//! `--android` comes first if the bridge is an Android phone, which can remove its Bluetooth keys without a person.
//! `--codes` comes next, and tries many wrong codes instead.
//! `--user` comes next, and joins a device that has an owner already.
//! `--absent` comes next: it joins like that, and comes back after flight mode and after a restart of the phone.
//! `--together <seconds>` comes next: it joins like that, and is then connected at the same time as the owner, which runs
//! `story::together` too. `scripts/two_phones.py` starts both. With a stand-in, this plays both phones.
//! `--breaks <number>` comes first, and breaks the connection so many times after the story.
//! `--stay <seconds> <times>` holds one connection after the other for so long. With `--android`, the phone joins as a user
//! first, and its app is in the background. Otherwise it comes after the story.
//!
//! It keeps its keys only in memory, and prints none.
#![forbid(unsafe_code)]

use std::{
    os::unix::net::UnixListener,
    process::{Child, Command, ExitCode, Stdio},
    time::{Duration, Instant},
};

use auris_phone::{
    bridge::{Bad, Bridge, Button},
    story::{
        Role, breaks, codes, joined, late, light, now, reset, stay, story, together, user,
        user_back, user_flight,
    },
};

fn main() -> ExitCode {
    let mut arguments: Vec<_> = std::env::args().skip(1).collect();
    let mut times = 0;
    let android = arguments.first().is_some_and(|first| first == "--android");
    if android {
        arguments.remove(0);
    }
    let only_codes = arguments.first().is_some_and(|first| first == "--codes");
    if only_codes {
        arguments.remove(0);
    }
    let only_user = arguments.first().is_some_and(|first| first == "--user");
    if only_user {
        arguments.remove(0);
    }
    let absent = arguments.first().is_some_and(|first| first == "--absent");
    if absent {
        arguments.remove(0);
    }
    if arguments.first().is_some_and(|first| first == "--breaks") {
        times = arguments.get(1).and_then(|n| n.parse().ok()).unwrap_or(0);
        arguments.drain(..arguments.len().min(2));
        if times == 0 {
            arguments.clear();
        }
    }
    let mut seconds = None;
    if arguments.first().is_some_and(|first| first == "--together") {
        seconds = arguments.get(1).and_then(|n| n.parse().ok());
        arguments.drain(..arguments.len().min(2));
        if seconds.is_none() {
            arguments.clear();
        }
    }
    let mut stays = None;
    if arguments.first().is_some_and(|first| first == "--stay") {
        let number = |at: usize| arguments.get(at).and_then(|n| n.parse().ok());
        stays = number(1).zip(number(2).filter(|times| *times > 0));
        arguments.drain(..arguments.len().min(3));
        if stays.is_none() {
            arguments.clear();
        }
    }
    let stand_in = arguments.first().is_some_and(|first| first == "--stand-in");
    if stand_in {
        arguments.remove(0);
    }
    if arguments.is_empty() {
        eprintln!(
            "usage: auris-phone [--android] [--codes | --user | --absent | --together <seconds> | --stay <seconds> <times> | --breaks <number>] [--stand-in] <bridge> [arguments]"
        );
        return ExitCode::from(2);
    }
    let button = match (stand_in, android) {
        (true, _) => Button::StandIn,
        (_, true) => Button::Android,
        _ => Button::Script,
    };
    let result = match (absent, seconds) {
        _ if stays.is_some() => be_long(&arguments, button, stays.unwrap_or_default()),
        (true, _) => be_absent(&arguments, button),
        (_, Some(seconds)) if stand_in => be_both(&arguments, seconds),
        (_, Some(seconds)) => be_beside(&arguments, button, seconds),
        _ => play(&arguments, button, only_codes, only_user, times),
    };
    match result {
        Ok(()) if stand_in => println!(
            "phone test done with a STAND-IN and a simulated device, all passed. No radio was used."
        ),
        Ok(()) => println!("phone test done over the radio, all passed"),
        Err(why) => {
            println!("FAIL {why}");
            println!("phone test done, FAILED");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

/// The program that has the radio.
struct Program(Child);

impl Drop for Program {
    fn drop(&mut self) {
        // It ends when it hears nothing more. After a while, it has to.
        let end = Instant::now() + Duration::from_secs(3);
        while Instant::now() < end {
            if !matches!(self.0.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn play(
    command: &[String],
    button: Button,
    only_codes: bool,
    only_user: bool,
    times: usize,
) -> Result<(), Bad> {
    // The program is dropped after the bridge, which closes its input.
    let (program, bridge) = open(command, button)?;
    if only_user {
        now(user(&bridge))?;
    } else if only_codes {
        now(codes(&bridge))?;
        // The simulated device has a clock of its own, which does not wait.
        if button != Button::StandIn {
            now(late(&bridge))?;
        }
    } else {
        let kept = now(story(&bridge))?;
        if times > 0 {
            now(light(&bridge, &kept))?;
            now(breaks(&bridge, &kept, times))?;
        }
        if bridge.can_forget() {
            now(reset(&bridge, &kept))?;
        }
    }
    close(program, bridge)
}

/// The phone that is a user goes away by flight mode, and then by its own restart.
fn be_absent(command: &[String], button: Button) -> Result<(), Bad> {
    let (program, bridge) = open(command, button)?;
    let kept = now(user_flight(&bridge))?;
    close(program, bridge)?;
    println!("\nThe phone starts again");
    let restarted = Command::new(&command[0]).arg("restart").status();
    if !restarted.is_ok_and(|code| code.success()) {
        return Err("the phone did not start again".into());
    }
    let (program, bridge) = open(command, button)?;
    now(user_back(&bridge, &kept))?;
    close(program, bridge)
}

/// A user with its app in the background, in long connections one after the other. A loss does not stop the next one.
fn be_long(
    command: &[String],
    button: Button,
    (seconds, times): (usize, usize),
) -> Result<(), Bad> {
    let (program, bridge) = open(command, button)?;
    // An Android phone joins the owner. Without one, this is the only phone, and becomes the owner.
    let (kept, role) = if button == Button::Android {
        (now(joined(&bridge))?, Role::User)
    } else {
        (now(story(&bridge))?, Role::Owner)
    };
    if button == Button::Android {
        let hidden = Command::new(&command[0]).arg("behind").status();
        if !hidden.is_ok_and(|code| code.success()) {
            return Err("the app could not be sent to the background".into());
        }
    }
    let mut lost = 0;
    for time in 1..=times {
        println!("\nLong connection {time} of {times}");
        if let Err(why) = now(stay(&bridge, &kept, role, seconds, 1)) {
            println!("LOST {time} of {times}: {why}");
            lost += 1;
        }
    }
    if lost > 0 {
        return Err(format!("{lost} of {times} long connections did not hold"));
    }
    close(program, bridge)
}

/// The phone that is a user, beside the owner on another phone.
fn be_beside(command: &[String], button: Button, seconds: usize) -> Result<(), Bad> {
    let (program, bridge) = open(command, button)?;
    let kept = now(joined(&bridge))?;
    now(together(&bridge, &kept, Role::User, seconds))?;
    close(program, bridge)
}

/// Both phones at one simulated device, which has a socket for the second one.
fn be_both(command: &[String], seconds: usize) -> Result<(), Bad> {
    let no = |error| format!("no socket for the second phone: {error}");
    let path = std::env::temp_dir().join(format!("auris-phone-{}", std::process::id()));
    let listener = UnixListener::bind(&path).map_err(no)?;
    let more = ["two".to_owned(), path.display().to_string()];
    let opened = open(&[command, &more].concat(), Button::StandIn);
    let _ = std::fs::remove_file(&path);
    let (program, bridge) = opened?;
    // It has connected before it was ready.
    let (from, _) = listener.accept().map_err(no)?;
    let to = from.try_clone().map_err(no)?;
    let owner = now(story(&bridge))?;
    let user = std::thread::spawn(move || {
        let bridge = Bridge::start(from, to, Button::StandIn)?;
        let kept = now(joined(&bridge))?;
        now(together(&bridge, &kept, Role::User, seconds))
    });
    now(together(&bridge, &owner, Role::Owner, seconds))?;
    user.join().map_err(|_| "the second phone has stopped")??;
    close(program, bridge)
}

fn open(command: &[String], button: Button) -> Result<(Program, Bridge), Bad> {
    let child = Command::new(&command[0])
        .args(&command[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| format!("the bridge does not start: {error}"))?;
    let mut program = Program(child);
    let (to, from) = (program.0.stdin.take(), program.0.stdout.take());
    let bridge = Bridge::start(from.unwrap(), to.unwrap(), button)?;
    Ok((program, bridge))
}

fn close(mut program: Program, bridge: Bridge) -> Result<(), Bad> {
    bridge.end()?;
    match program.0.wait() {
        Ok(code) if code.success() => Ok(()),
        other => Err(format!("the bridge ended with {other:?}")),
    }
}
