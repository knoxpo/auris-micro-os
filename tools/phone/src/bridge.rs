//! The side that has the radio, or its stand-in, and the button of the device.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    io::{Read, Write},
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    time::{Duration, Instant},
};

use auris_protocol::auris::Reason;

use crate::{
    Link, No, Value,
    known::Kept,
    lines::{Lines, Order, Said},
};

/// Something is not as it has to be.
pub type Bad = String;

/// How long each answer may take, in seconds. The person may have to answer macOS in the first two.
const READY: u64 = 180;
const CONNECTED: u64 = 80;
const WRITTEN: u64 = 40;
/// The device calculates for about half a second, and waits for flash.
const REPLY: u64 = 15;
/// The device ends a connection without a proof so long after Welcome.
const PROOF: u64 = 60;
/// So long the script may take, with a person who has to press.
const ASKED: u64 = 120;
/// So long somebody may take to carry the phone away.
const AWAY: u64 = 180;
/// And so long to start back, before the phone looks for the device again.
const BACK: Duration = Duration::from_secs(15);
/// So long an Android phone stays in flight mode. A person takes longer anyway.
const FLIGHT: Duration = Duration::from_secs(5);
/// So long somebody has to remove the device from the Bluetooth settings of the phone.
const FORGET: Duration = Duration::from_secs(25);
/// This much of it is for the proof itself, after somebody has pressed the button.
const PROOF_NEEDS: u64 = 15;
/// The radio may lose a connection.
const TRIES: usize = 3;

/// Who reaches the button of the device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// The bridge is a stand-in with a simulated device.
    StandIn,
    /// `scripts/mac_phone.py`, over the input and output of this program.
    Script,
    /// The same, and the bridge is an Android phone, which can remove its Bluetooth keys without a person.
    Android,
    /// The same script, but the app around the bridge passes it on.
    App,
}

pub struct Bridge {
    to: RefCell<Option<Box<dyn Write>>>,
    from: Receiver<Result<Said, Bad>>,
    button: Button,
    connections: Cell<usize>,
}

/// Reads until the bridge ends, or says something wrong.
fn listen(mut from: impl Read, to: Sender<Result<Said, Bad>>) {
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
    /// Waits until the other side may use the radio.
    pub fn start(
        from: impl Read + Send + 'static,
        to: impl Write + 'static,
        button: Button,
    ) -> Result<Self, Bad> {
        let (sender, heard) = channel();
        std::thread::spawn(move || listen(from, sender));
        let bridge = Self {
            to: RefCell::new(Some(Box::new(to))),
            from: heard,
            button,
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
        self.button(Order::Press, "press")
    }

    /// The same while the phone is connected without a proof. The device does not wait long for that.
    pub fn press_for_proof(&self, welcome: Instant) -> Result<(), Bad> {
        let left = seconds_to_press(welcome.elapsed());
        self.button(Order::Press, &format!("press {left}"))
    }

    /// The device forgets all phones. Gives what was seen of that.
    pub fn hold(&self) -> Result<&'static str, Bad> {
        self.button(Order::Hold, "hold")?;
        // The phone would offer its old keys first, and wait for half a minute.
        if self.can_forget() {
            self.forget()?;
        }
        Ok(match self.button == Button::StandIn {
            true => "the simulated device says that its factory reset is done",
            false => "the device has started again after BOOT was held",
        })
    }

    /// Whether the device can start again. A simulated one cannot.
    pub fn can_restart(&self) -> bool {
        self.button != Button::StandIn
    }

    /// Starts the device again, as if its power had been away. Its phones stay.
    pub fn restart(&self, radio: Radio<'_>) -> Result<(), Bad> {
        let mut is_done = matches!(self.button, Button::Script | Button::Android);
        match is_done {
            true => ask_script("restart")?,
            false => self.order(&Order::Ask("restart".into()))?,
        }
        let mut is_gone = false;
        while !(is_done && is_gone) {
            match self.hear(ASKED)? {
                Said::Done if !is_done => is_done = true,
                Said::Disconnected if !is_gone => is_gone = true,
                Said::Failed(why) => return Err(why),
                other => return Err(unexpected(&other)),
            }
        }
        drop(radio);
        Ok(())
    }

    /// Gives the radio a frame, and does not wait for anything.
    pub fn throw(&self, frame: Vec<u8>) -> Result<(), Bad> {
        self.order(&Order::Write(frame))
    }

    /// Leaves at once, whatever is on its way.
    pub fn break_off(&self, radio: Radio<'_>) -> Result<(), Bad> {
        self.order(&Order::Disconnect)?;
        self.ended(radio)
    }

    /// The same, but asks nobody whether the device has noticed it. An app that is alone would wait for ever.
    pub fn break_off_alone(&self, radio: Radio<'_>) -> Result<(), Bad> {
        self.order(&Order::Disconnect)?;
        self.hears_the_end(radio, REPLY)
    }

    /// Waits for the end of the connection. What else still comes does not count.
    pub fn ended(&self, radio: Radio<'_>) -> Result<(), Bad> {
        self.ends_within(radio, REPLY)
    }

    /// Waits until somebody has carried the phone out of reach, and lets them come back.
    pub fn away(&self, radio: Radio<'_>) -> Result<(), Bad> {
        println!(
            "\n>>> PLEASE CARRY THE PHONE AWAY until the next message, within {AWAY} seconds\n"
        );
        self.ends_within(radio, AWAY)?;
        println!("\n>>> PLEASE COME BACK to the board now\n");
        std::thread::sleep(BACK);
        Ok(())
    }

    /// Waits until flight mode has ended the connection, and turns it off. The next connection waits for Bluetooth.
    pub fn flight(&self, radio: Radio<'_>) -> Result<(), Bad> {
        let by_script = self.button == Button::Android;
        if by_script {
            self.order(&Order::Flight(true))?;
        } else {
            println!(
                "\n>>> PLEASE TURN ON FLIGHT MODE within {AWAY} seconds. Bluetooth has to be off too. Come back to this app\n"
            );
        }
        self.ends_within(radio, AWAY)?;
        if by_script {
            std::thread::sleep(FLIGHT);
            return self.order(&Order::Flight(false));
        }
        println!("\n>>> PLEASE TURN FLIGHT MODE OFF now, and come back to this app\n");
        Ok(())
    }

    /// Whether the phone can remove its Bluetooth keys without a person.
    pub fn can_forget(&self) -> bool {
        matches!(self.button, Button::Android | Button::StandIn)
    }

    /// Lets somebody remove the device from the Bluetooth settings. No program can do that on an iPhone.
    pub fn forget(&self) -> Result<(), Bad> {
        if self.can_forget() {
            return self.does(&Order::Forget, REPLY);
        }
        let seconds = FORGET.as_secs();
        println!(
            "\n>>> PLEASE REMOVE \"Lamp\" in the Bluetooth settings, and open this app again, within {seconds} seconds\n"
        );
        std::thread::sleep(FORGET);
        Ok(())
    }

    fn ends_within(&self, radio: Radio<'_>, seconds: u64) -> Result<(), Bad> {
        self.hears_the_end(radio, seconds)?;
        self.left()
    }

    fn hears_the_end(&self, radio: Radio<'_>, seconds: u64) -> Result<(), Bad> {
        let end = Instant::now() + Duration::from_secs(seconds);
        while self.hear(end.saturating_duration_since(Instant::now()).as_secs())?
            != Said::Disconnected
        {}
        drop(radio);
        Ok(())
    }

    /// `script` is the order for `mac_phone.py`.
    fn button(&self, order: Order, script: &str) -> Result<(), Bad> {
        if self.button != Button::StandIn {
            return self.ask(script);
        }
        self.does(&order, REPLY)
    }

    /// Asks `scripts/mac_phone.py`, which has the cable to the board.
    fn ask(&self, what: &str) -> Result<(), Bad> {
        match self.button {
            Button::Script | Button::Android => ask_script(what),
            _ => self.does(&Order::Ask(what.into()), ASKED),
        }
    }

    fn does(&self, order: &Order, seconds: u64) -> Result<(), Bad> {
        self.order(order)?;
        match self.hear(seconds)? {
            Said::Done => Ok(()),
            Said::Failed(why) => Err(why),
            other => Err(unexpected(&other)),
        }
    }

    /// Keeps the keys of this phone where the system keeps such things. Only the app has such a place.
    pub fn keep(&self, kept: &Kept) -> Result<(), Bad> {
        match self.button {
            Button::App => self.does(&Order::Keep(kept.to_bytes()), REPLY),
            _ => Ok(()),
        }
    }

    /// What the app has kept, also from an earlier start.
    pub fn kept(&self) -> Result<Kept, Bad> {
        self.order(&Order::Kept)?;
        match self.hear(REPLY)? {
            Said::Kept(bytes) => {
                Kept::from_bytes(&bytes).ok_or("the stored key has a wrong length".into())
            }
            Said::Failed(why) => Err(why),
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
        self.left()
    }

    /// Waits until the device has noticed that the phone is gone.
    pub fn left(&self) -> Result<(), Bad> {
        match self.button {
            Button::StandIn => Ok(()),
            _ => self.ask("left"),
        }
    }

    /// The other side has to end by itself, and say nothing more.
    pub fn end(self) -> Result<(), Bad> {
        self.to.take();
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            match self
                .from
                .recv_timeout(end.saturating_duration_since(Instant::now()))
            {
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
                Err(RecvTimeoutError::Timeout) => return Err("the bridge does not end".into()),
                Ok(Ok(Said::Note(_))) => {}
                Ok(Ok(other)) => return Err(unexpected(&other)),
                Ok(Err(why)) => return Err(why),
            }
        }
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
