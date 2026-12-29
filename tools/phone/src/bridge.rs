//! The program that has the radio, or its stand-in, and the button of the device.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    io::{Read, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    time::{Duration, Instant},
};

use auris_phone::{
    Link, No, Value,
    lines::{Lines, Order, Said},
};
use auris_protocol::auris::Reason;

use super::Bad;

/// How long each answer may take, in seconds. The person may have to answer macOS in the first two.
const READY: u64 = 180;
const CONNECTED: u64 = 80;
const WRITTEN: u64 = 40;
/// The device calculates for about half a second, and waits for flash.
const REPLY: u64 = 15;
/// The device ends a connection without a proof so long after Welcome.
const PROOF: u64 = 60;
/// This much of it is for the proof itself, after somebody has pressed the button.
const PROOF_NEEDS: u64 = 15;
/// The radio may lose a connection.
const TRIES: usize = 3;

pub struct Bridge {
    child: RefCell<Child>,
    to: RefCell<Option<ChildStdin>>,
    from: Receiver<Result<Said, Bad>>,
    stand_in: bool,
    connections: Cell<usize>,
}

/// Reads until the bridge ends, or says something wrong.
fn listen(mut from: ChildStdout, to: Sender<Result<Said, Bad>>) {
    let (mut lines, mut some) = (Lines::default(), [0; 4096]);
    let wrong = |why: &dyn std::fmt::Debug| {
        let _ = to.send(Err(format!("a line of the bridge is damaged: {why:?}")));
    };
    loop {
        let length = match from.read(&mut some) {
            Ok(0) | Err(_) => match lines.end() {
                Ok(()) => return,
                Err(why) => return wrong(&why),
            },
            Ok(length) => length,
        };
        lines.put(&some[..length]);
        loop {
            let said = match lines.next_line() {
                Ok(None) => break,
                Ok(Some(line)) => Said::read(&line),
                Err(why) => Err(why),
            };
            match said {
                Ok(said) => {
                    if to.send(Ok(said)).is_err() {
                        return;
                    }
                }
                Err(why) => return wrong(&why),
            }
        }
    }
}

impl Bridge {
    pub fn start(command: &[String], stand_in: bool) -> Result<Self, Bad> {
        let mut child = Command::new(&command[0])
            .args(&command[1..])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| format!("the bridge does not start: {error}"))?;
        let (sender, from) = channel();
        let (to, out) = (child.stdin.take(), child.stdout.take());
        let out = out.expect("it is piped");
        std::thread::spawn(move || listen(out, sender));
        let bridge = Self {
            child: RefCell::new(child),
            to: RefCell::new(to),
            from,
            stand_in,
            connections: Cell::new(0),
        };
        match bridge.hear(READY)? {
            Said::Ready => Ok(bridge),
            Said::Failed(why) => Err(why),
            other => Err(unexpected(&other)),
        }
    }

    /// The next line that is not only for the person.
    fn hear(&self, seconds: u64) -> Result<Said, Bad> {
        let end = Instant::now() + Duration::from_secs(seconds);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.from.recv_timeout(left) {
                Ok(Ok(Said::Note(text))) => println!("     bridge: {text}"),
                Ok(said) => return said,
                Err(RecvTimeoutError::Timeout) => {
                    return Err(format!("the bridge said nothing for {seconds} seconds"));
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("the bridge has ended. If macOS asked for Bluetooth and somebody refused, it says so in \
                         System Settings under Privacy & Security, Bluetooth"
                        .into());
                }
            }
        }
    }

    fn order(&self, order: &Order) -> Result<(), Bad> {
        let mut to = self.to.borrow_mut();
        let to = to.as_mut().ok_or("the bridge is closed")?;
        let line = order.line() + "\n";
        let sent = to.write_all(line.as_bytes()).and_then(|()| to.flush());
        // What it said last is a better reason.
        sent.map_err(|_| match self.hear(1) {
            Ok(Said::Failed(why)) | Err(why) => why,
            Ok(other) => unexpected(&other),
        })
    }

    /// Nobody has connected again since the first time.
    pub fn is_first(&self) -> bool {
        self.connections.get() == 1
    }

    /// Opens pairing for 60 seconds. Nobody is connected, so there is time to press the button by hand.
    pub fn press(&self) -> Result<(), Bad> {
        self.button(&Order::Press, "press")
    }

    /// The same while the phone is connected without a proof. The device does not wait long for that.
    pub fn press_for_proof(&self, welcome: Instant) -> Result<(), Bad> {
        let left = seconds_to_press(welcome.elapsed());
        self.button(&Order::Press, &format!("press {left}"))
    }

    /// The device forgets all phones. Gives what was seen of that.
    pub fn hold(&self) -> Result<&'static str, Bad> {
        self.button(&Order::Hold, "hold")?;
        Ok(match self.stand_in {
            true => "the simulated device says that its factory reset is done",
            false => "the device has started again after BOOT was held",
        })
    }

    /// `script` is the order for `mac_phone.py`.
    fn button(&self, order: &Order, script: &str) -> Result<(), Bad> {
        if !self.stand_in {
            return ask_script(script);
        }
        self.order(order)?;
        match self.hear(REPLY)? {
            Said::Done => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    /// Connects, encrypts and listens to the replies. `press` opens pairing before each try.
    pub fn connect(&self, press: bool) -> Result<Radio<'_>, Bad> {
        let mut tries = 0;
        loop {
            tries += 1;
            if press {
                self.press()?;
            }
            self.order(&Order::Connect)?;
            match self.hear(CONNECTED)? {
                Said::Connected(room) => {
                    self.connections.update(|n| n + 1);
                    if tries > 1 {
                        println!("     it worked at try {tries}");
                    }
                    println!(
                        "ok   connected, and Bluetooth is encrypted. That does not say who the phone is"
                    );
                    return Ok(Radio {
                        bridge: self,
                        room,
                        waiting: RefCell::default(),
                        why: RefCell::default(),
                    });
                }
                Said::Failed(why) if tries < TRIES => {
                    println!("     try {tries} did not work: {why}");
                }
                Said::Failed(why) => return Err(format!("no connection. {why}")),
                other => return Err(unexpected(&other)),
            }
        }
    }

    pub fn leave(&self, radio: Radio<'_>) -> Result<(), Bad> {
        self.order(&Order::Disconnect)?;
        match self.hear(REPLY)? {
            Said::Disconnected if radio.waiting.borrow().is_empty() => {}
            Said::Disconnected => {
                return Err("the device said something that nobody asked for".into());
            }
            Said::Failed(why) => return Err(why),
            other => return Err(unexpected(&other)),
        }
        match self.stand_in {
            true => Ok(()),
            false => ask_script("left"),
        }
    }

    /// The bridge has to end by itself, and say nothing more.
    pub fn end(self) -> Result<(), Bad> {
        self.to.take();
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            match self
                .from
                .recv_timeout(end.saturating_duration_since(Instant::now()))
            {
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => return Err("the bridge does not end".into()),
                Ok(Ok(Said::Note(_))) => {}
                Ok(Ok(other)) => return Err(unexpected(&other)),
                Ok(Err(why)) => return Err(why),
            }
        }
        let code = self.child.borrow_mut().wait();
        match code {
            Ok(code) if code.success() => Ok(()),
            other => Err(format!("the bridge ended with {other:?}")),
        }
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        // It ends when it hears nothing more. After a while, it has to.
        self.to.take();
        let mut child = self.child.borrow_mut();
        let end = Instant::now() + Duration::from_secs(3);
        while Instant::now() < end {
            if !matches!(child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// How long somebody may take to press the button, so long after Welcome.
fn seconds_to_press(since: Duration) -> u64 {
    // A second that has begun is gone.
    (PROOF - PROOF_NEEDS).saturating_sub(since.as_secs() + 1)
}

fn unexpected(said: &Said) -> Bad {
    let word = said.line();
    let word = word.split(' ').next().unwrap_or_default();
    format!("the bridge said {word:?} at the wrong time")
}

/// Asks `scripts/mac_phone.py`, which has the cable to the board.
fn ask_script(what: &str) -> Result<(), Bad> {
    println!("@{what}");
    let mut answer = String::new();
    let read = std::io::stdin().read_line(&mut answer);
    match (read, answer.trim_end().split_once(' ')) {
        (Ok(_), None) if answer == "done\n" => Ok(()),
        (Ok(_), Some(("failed", why))) => Err(why.into()),
        _ => Err("nobody can press the button. Start this with scripts/mac_phone_test.sh".into()),
    }
}

/// One connection.
pub struct Radio<'a> {
    bridge: &'a Bridge,
    room: usize,
    /// Replies that came before somebody waited for them.
    waiting: RefCell<VecDeque<Vec<u8>>>,
    /// Why it went silent.
    why: RefCell<Option<Bad>>,
}

impl Radio<'_> {
    pub fn why(&self, no: No) -> Bad {
        match no {
            No::Refused(reason, wait) => {
                let reason = REASONS.iter().find(|known| **known as u8 == reason);
                format!("the device refused with {reason:?}, and says to wait {wait} ms")
            }
            No::Silent => self.why.take().unwrap_or("the device is silent".into()),
            No::Wrong => "a message is not what the device has to say here. It may have been changed on its way".into(),
        }
    }

    fn silent(&self, why: Bad) -> No {
        self.why.replace(Some(why));
        No::Silent
    }

    fn hear(&self, seconds: u64) -> Result<Said, No> {
        match self.bridge.hear(seconds) {
            Ok(Said::Disconnected) => {
                Err(self.silent("the device has ended the connection".into()))
            }
            Ok(Said::Failed(why)) | Err(why) => Err(self.silent(why)),
            Ok(said) => Ok(said),
        }
    }
}

const REASONS: [Reason; 15] = [
    Reason::Unknown,
    Reason::Malformed,
    Reason::TooLarge,
    Reason::Version,
    Reason::NotProved,
    Reason::NotAllowed,
    Reason::Closed,
    Reason::Blocked,
    Reason::Busy,
    Reason::OutOfRange,
    Reason::NeedsLease,
    Reason::LeaseTaken,
    Reason::NotNow,
    Reason::Failed,
    Reason::OwnersPlace,
];

impl Link for Radio<'_> {
    fn room(&self) -> usize {
        self.room.min(auris_protocol::MAX_FRAME)
    }

    async fn write(&self, frame: &[u8]) -> Result<(), No> {
        let sent = self.bridge.order(&Order::Write(frame.into()));
        sent.map_err(|why| self.silent(why))?;
        loop {
            match self.hear(WRITTEN)? {
                Said::Written => return Ok(()),
                // The answer can be faster than the confirmation.
                Said::Reply(frame) => self.waiting.borrow_mut().push_back(frame),
                other => return Err(self.silent(unexpected(&other))),
            }
        }
    }

    async fn frame(&self) -> Result<(Value, Vec<u8>), No> {
        if let Some(frame) = self.waiting.borrow_mut().pop_front() {
            return Ok((Value::Reply, frame));
        }
        match self.hear(REPLY)? {
            Said::Reply(frame) => Ok((Value::Reply, frame)),
            other => Err(self.silent(unexpected(&other))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_press_leaves_time_for_the_proof() {
        for (since, left) in [
            (0, 44),
            (900, 44),
            (1_000, 43),
            (43_999, 1),
            (44_000, 0),
            (90_000, 0),
        ] {
            assert_eq!(
                seconds_to_press(Duration::from_millis(since)),
                left,
                "{since}"
            );
        }
    }
}
