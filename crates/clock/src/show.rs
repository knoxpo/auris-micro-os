//! What `auris inspect power` says about the time. Only a program with a clock and a shell holds this.

use core::fmt::{Result, Write};

use crate::{Clock, Moment, Source, Utc, Zone};

/// Writes a line for the time, one for the place, and one for the last jump.
pub fn show(out: &mut dyn Write, clock: &Clock, zone: Option<&Zone>, now: Moment) -> Result {
    let (Some(utc), Some(state)) = (clock.now(now), clock.state(now)) else {
        return out.write_str("time       unknown. Nothing has set it since the power came on\n");
    };
    let by = name(state.source);
    write!(out, "time       {utc}, set by {by} ")?;
    span(out, state.ago_ms)?;
    out.write_str(" ago, within ")?;
    span(out, state.within_ms.next_multiple_of(1000))?;
    out.write_str("\n")?;
    if let Some(zone) = zone {
        local(out, zone, utc)?;
    }
    if let Some(jump) = clock.jump() {
        let (from, to, by) = (jump.from, jump.to, name(jump.source));
        writeln!(out, "last jump  from {from} to {to}, by {by}")?;
    }
    Ok(())
}

fn local(out: &mut dyn Write, zone: &Zone, utc: Utc) -> Result {
    let offset = zone.offset(utc);
    let (sign, minutes) = (
        if offset < 0 { '-' } else { '+' },
        offset.unsigned_abs() / 60,
    );
    let (hours, minutes) = (minutes / 60, minutes % 60);
    let local = zone.local(utc);
    writeln!(out, "local      {local}, UTC{sign}{hours:02}:{minutes:02}")
}

/// As it goes into a sentence.
pub(crate) fn name(source: Source) -> &'static str {
    match source {
        Source::Computer => "a computer",
        Source::Phone => "a phone",
        Source::ClockPart => "the clock part",
        Source::Network => "a network",
        Source::Program => "the program",
    }
}

/// The two largest parts of it.
fn span(out: &mut dyn Write, ms: u64) -> Result {
    let seconds = ms / 1000;
    let (large, small) = match seconds {
        0..60 => return write!(out, "{seconds} s"),
        60..3600 => ((seconds / 60, "min"), (seconds % 60, "s")),
        3600..86_400 => ((seconds / 3600, "h"), (seconds / 60 % 60, "min")),
        _ => ((seconds / 86_400, "d"), (seconds / 3600 % 24, "h")),
    };
    write!(out, "{} {} {} {}", large.0, large.1, small.0, small.1)
}
