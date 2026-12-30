//! A stand-in for a connection that knows the time, such as Bluetooth or Wi-Fi. **This is all that a real one has
//! to do for the clock:** prove who it is, call `clock::offer` once when it is up, and once a day while it
//! stays up. It knows nothing of time zones or sleep, and the clock knows nothing of it.

use auris::{
    Deadline, Duration, Queue, ThreadCx,
    clock::{self, Reading, Source, Utc},
};

/// What the other side sends after it has connected.
#[derive(Clone, Copy)]
pub struct Hello {
    /// A real connection has keys for this, and never sends a secret.
    pub proof: u32,
    pub utc: Utc,
}

const PROOF: u32 = 0x600D_C10C;
/// For the tests, a day of this connection lasts this long.
const DAY: Duration = Duration::from_millis(1500);

/// `Some` is a connection that is made, and `None` its end.
pub static LINE: Queue<Option<Hello>, 2> = Queue::new();

#[auris::thread(priority = 3, stack = 3072)]
pub fn connection(cx: ThreadCx) -> ! {
    let mut other: Option<(Hello, auris::Instant)> = None;
    let mut due = Deadline::NEVER;
    loop {
        match LINE.receive(&cx, due) {
            // Nobody hears of the time before the proof.
            Ok(Some(hello)) if hello.proof != PROOF => {}
            Ok(Some(hello)) => other = Some((hello, cx.now())),
            Ok(None) => other = None,
            // Still connected after a day.
            Err(_) => {}
        }
        due = Deadline::NEVER;
        if let Some((hello, since)) = other {
            // A real one asks the other side again. This one knows how long ago it was.
            let ago = (cx.now() - since).as_micros() / 1000;
            let _ = clock::offer(Reading {
                utc: Utc::from_millis(hello.utc.as_millis() + ago),
                taken: cx.now(),
                within: Duration::from_millis(1000),
                source: Source::Network,
            });
            due = Deadline::at(cx.now() + DAY);
        }
    }
}

pub fn connect(cx: &ThreadCx, proven: bool, utc: Utc) {
    let proof = if proven { PROOF } else { 0 };
    let _ = LINE.send(cx, Some(Hello { proof, utc }), Deadline::NEVER);
    // It is more urgent than nothing here, so give it its turn.
    cx.sleep(Duration::from_millis(50));
}

pub fn disconnect(cx: &ThreadCx) {
    let _ = LINE.send(cx, None, Deadline::NEVER);
    cx.sleep(Duration::from_millis(50));
}
