//! What the command `power` says. Only a program that sleeps holds this, apart from the two small functions at
//! the end.

use core::fmt::{Result, Write};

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

/// Writes it all. `locks` calls what it gets for everything that keeps the device awake, with how long it already
/// does, and how long it should at most. Both are in milliseconds, or 0 if there is no such time. `uptime` is in
/// microseconds.
pub fn power(
    out: &mut dyn Write,
    sleep: Sleep,
    uptime: u64,
    locks: impl FnOnce(&mut dyn FnMut(&str, u32, u32)),
) -> Result {
    match sleep {
        Sleep::Light { broken: true, .. } => {
            out.write_str(
                "sleep      light, but the chip did not fall asleep, so it stays awake\n",
            )?;
        }
        Sleep::Light {
            times,
            by_pins,
            slept,
            latest,
            margin,
            broken: false,
        } => {
            out.write_str("sleep      light, while all threads wait\nslept      ")?;
            time(out, slept)?;
            out.write_str(" of ")?;
            time(out, uptime)?;
            write!(
                out,
                ", {times} times\nwoken by   a pin {by_pins} times, otherwise the time\n\
                 deadlines  at most {}.{:03} ms late. It wakes {}.{:03} ms before them\n",
                latest / 1000,
                latest % 1000,
                margin / 1000,
                margin % 1000
            )?;
        }
        Sleep::Deep { every, woken } => {
            out.write_str("sleep      deep, when the program asks for it")?;
            if every != 0 {
                out.write_str(", and wakes every ")?;
                time(out, every)?;
            }
            out.write_str("\nwoken by   ")?;
            match woken {
                None => out.write_str("nothing, this start is no wake-up")?,
                Some((_, 0)) => out.write_str("the time")?,
                Some((_, pins)) => {
                    out.write_str("GPIO")?;
                    for pin in (0..64).filter(|pin| pins >> pin & 1 != 0) {
                        write!(out, " {pin}")?;
                    }
                }
            }
            out.write_str("\n")?;
        }
    }
    let mut result = Ok(());
    let mut free = true;
    locks(&mut |name, held, limit| {
        free = false;
        result = result.and_then(|()| lock(out, name, held, limit));
    });
    result?;
    if free {
        out.write_str("awake for  nothing\n")?;
    }
    Ok(())
}

/// Says when the device sleeps by itself, and what the last use was. `after` and `ago` are in milliseconds, and
/// `light` is how it sleeps then.
pub fn unused(
    out: &mut dyn Write,
    after: Option<u32>,
    light: bool,
    ago: u64,
    by: LastUse,
) -> Result {
    if let Some(after) = after {
        let how = if light { "light" } else { "deep" };
        write!(out, "by itself  {how}, after ")?;
        time(out, u64::from(after) * 1000)?;
        out.write_str(" without use\n")?;
    }
    out.write_str("last use   ")?;
    time(out, ago * 1000)?;
    match by {
        LastUse::Pin(pin) => writeln!(out, " ago, GPIO {pin}"),
        LastUse::Other(name) => writeln!(out, " ago, {name}"),
    }
}

/// What the last use was.
#[derive(Clone, Copy, Debug)]
pub enum LastUse {
    Pin(u8),
    Other(&'static str),
}

fn lock(out: &mut dyn Write, name: &str, held: u32, limit: u32) -> Result {
    out.write_str("awake for  ")?;
    visible(out, name)?;
    if limit != 0 {
        let too_long = if held > limit { ", TOO LONG" } else { "" };
        let (held, limit) = (held / 1000, limit.div_ceil(1000));
        write!(out, ", {held} s of {limit} s{too_long}")?;
    }
    out.write_str("\n")
}

pub(crate) fn time(out: &mut dyn Write, us: u64) -> Result {
    let seconds = (us / 1_000_000) as u32;
    let mut show = false;
    for (value, unit) in [
        (seconds / 86400, "d "),
        (seconds / 3600 % 24, "h "),
        (seconds / 60 % 60, "min "),
    ] {
        show |= value > 0;
        if show {
            write!(out, "{value} {unit}")?;
        }
    }
    write!(out, "{} s", seconds % 60)
}

/// A text can hold anything that the program wrote, also what would steer a terminal.
pub(crate) fn visible(out: &mut dyn Write, text: &str) -> Result {
    for c in text.chars() {
        out.write_char(if c.is_control() { ' ' } else { c })?;
    }
    Ok(())
}
