//! Measures one connection, so that a loss can be explained. docs/lost-connections.md says what the lines mean.

use auris::{
    bluetooth::{Phone, Timing, longest_pause},
    embassy_time::{Duration, with_timeout},
    println,
};

/// The same as in the example `bluetooth`.
#[path = "../../bluetooth/src/record.rs"]
mod record;
use record::{End, Minute, Record};

pub struct Watch {
    record: Record,
    timing: Option<Timing>,
    seconds: u32,
}

impl Watch {
    pub fn new() -> Self {
        // What was before does not count. With two phones, each one only sees the pauses since the other one has looked.
        longest_pause();
        Self {
            record: Record::new(),
            timing: None,
            seconds: 0,
        }
    }

    /// To be called once in a second.
    pub async fn second(&mut self, phone: &Phone<'_>) {
        self.seconds += 1;
        let timing = phone.timing();
        if self.timing.replace(timing) != Some(timing) {
            println!(
                "timing after {} s: a meeting every {}.{:02} ms, latency {}, lost after {} ms of silence",
                self.seconds,
                timing.interval.as_micros() / 1000,
                timing.interval.as_micros() % 1000 / 10,
                timing.latency,
                timing.timeout.as_millis()
            );
        }
        // Messages have to wait for this, so it may not take long.
        let signal = with_timeout(Duration::from_millis(100), phone.signal()).await;
        let pause = longest_pause().as_micros() / 1000;
        self.record.add(signal.ok().flatten(), pause);
        if self.seconds.is_multiple_of(60) {
            println!("connected for {} min", self.seconds / 60);
            println!("{}", Minute(&self.record));
        }
    }

    pub fn end(&self) {
        println!("it has lasted {} s", self.seconds);
        println!("{}", End(&self.record));
    }
}
