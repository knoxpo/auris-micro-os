//! What the device has measured in the last minute of a connection, one value for each second. It knows no chip, no
//! radio and no clock, so `scripts/check.sh` tests it on this computer.

use core::fmt;

/// How many seconds it keeps.
const KEPT: usize = 60;
/// How many pauses are printed one by one. The longest one of the whole connection is printed too.
const PAUSES: usize = 10;

#[derive(Clone, Copy)]
struct Second {
    /// In dBm. `None` if the controller did not know.
    signal: Option<i8>,
    /// The longest time without an interrupt of the radio, in milliseconds.
    pause: u16,
}

pub struct Record {
    seconds: [Second; KEPT],
    /// How many there were, with those that are not kept any more.
    count: usize,
    longest_pause: u16,
}

impl Record {
    pub const fn new() -> Self {
        let none = Second {
            signal: None,
            pause: 0,
        };
        Self {
            seconds: [none; KEPT],
            count: 0,
            longest_pause: 0,
        }
    }

    pub fn add(&mut self, signal: Option<i8>, pause_ms: u64) {
        let pause = u16::try_from(pause_ms).unwrap_or(u16::MAX);
        self.seconds[self.count % KEPT] = Second { signal, pause };
        self.count += 1;
        self.longest_pause = self.longest_pause.max(pause);
    }

    /// The newest ones, up to so many, from the oldest to the newest.
    fn last(&self, most: usize) -> impl Iterator<Item = Second> + Clone {
        let first = self.count - self.count.min(most).min(KEPT);
        (first..self.count).map(|n| self.seconds[n % KEPT])
    }
}

/// One line about the last minute.
pub struct Minute<'a>(pub &'a Record);

impl fmt::Display for Minute<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let seconds = self.0.last(KEPT);
        let signals = seconds.clone().filter_map(|second| second.signal);
        let known = signals.clone().count();
        let pause = seconds.map(|second| second.pause).max().unwrap_or(0);
        write!(f, "  signal: ")?;
        match (signals.clone().min(), signals.clone().max(), signals.last()) {
            (Some(weakest), Some(strongest), Some(now)) => {
                write!(f, "{weakest} to {strongest} dBm in {known} s, now {now}")?
            }
            _ => write!(f, "not known")?,
        }
        write!(f, ". Longest pause of the radio: {pause} ms")
    }
}

/// Two lines at the end of a connection, about the time right before it.
pub struct End<'a>(pub &'a Record);

impl fmt::Display for End<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "  signal in each second, the newest last, in dBm:")?;
        for second in self.0.last(KEPT) {
            match second.signal {
                Some(signal) => write!(f, " {signal}")?,
                None => write!(f, " ?")?,
            }
        }
        write!(f, "\n  longest pause of the radio in each second, in ms:")?;
        for second in self.0.last(PAUSES) {
            write!(f, " {}", second.pause)?;
        }
        write!(f, ". In the whole connection: {}", self.0.longest_pause)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_measured_yet() {
        let record = Record::new();
        let minute = "  signal: not known. Longest pause of the radio: 0 ms";
        assert_eq!(Minute(&record).to_string(), minute);
        let end = "  signal in each second, the newest last, in dBm:\n  \
                   longest pause of the radio in each second, in ms:. In the whole connection: 0";
        assert_eq!(End(&record).to_string(), end);
    }

    #[test]
    fn a_few_seconds() {
        let mut record = Record::new();
        record.add(None, 30);
        record.add(Some(-70), 31);
        record.add(Some(-91), 700);
        record.add(Some(-80), 29);
        let minute = "  signal: -91 to -70 dBm in 3 s, now -80. Longest pause of the radio: 700 ms";
        assert_eq!(Minute(&record).to_string(), minute);
        let end = "  signal in each second, the newest last, in dBm: ? -70 -91 -80\n  \
                   longest pause of the radio in each second, in ms: 30 31 700 29. In the whole connection: 700";
        assert_eq!(End(&record).to_string(), end);
    }

    #[test]
    fn only_the_last_minute_and_the_longest_pause_of_all() {
        let mut record = Record::new();
        record.add(Some(-20), 100_000);
        for n in 0..200 {
            record.add(Some(-1 - (n % 100) as i8), n);
        }
        let minute = Minute(&record).to_string();
        let expected =
            "  signal: -100 to -41 dBm in 60 s, now -100. Longest pause of the radio: 199 ms";
        assert_eq!(minute, expected);
        let end = End(&record).to_string();
        let (signals, pauses) = end.split_once('\n').unwrap();
        assert!(signals.contains("dBm: -41 -42 "), "{signals}");
        assert_eq!(signals.matches(" -").count(), KEPT);
        let expected =
            "in ms: 190 191 192 193 194 195 196 197 198 199. In the whole connection: 65535";
        assert!(pauses.ends_with(expected), "{pauses}");
    }
}
