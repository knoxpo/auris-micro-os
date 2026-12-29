//! How many packets each phone may have on their way, and for how long.
//!
//! The controller, the queue of the host and the memory for packets are there for all phones together. TrouBLE
//! 0.7.0 lets one connection use all of that. A phone that takes nothing, and does not even have to pair for
//! it, would keep all others waiting. So here:
//!
//! - Each phone has its own share of the places in the controller. A packet for a phone waits in the program
//!   until there is room in that share, so nothing in the queue of the host has to wait for a phone.
//! - A phone that takes no packet for [`LONGEST_HOLD`] has to go.
//! - So does one that asks more and more without taking the answers.

use embassy_time::{Duration, Instant};

/// How long the controller may hold packets of a phone that takes none of them.
///
/// Phones meet the device every 2 seconds at the least, by the rules of Apple. A packet that just missed one
/// meeting goes out at the next, and the one after that confirms it. That makes almost 4 seconds. So a phone that
/// is that slow has no reserve: it is disconnected if one of these packets gets lost on the air. Phones usually
/// meet the device many times in a second. It is less than the 5 seconds that Auris Connect gives a frame, so
/// every program sees the same end.
pub const LONGEST_HOLD: Duration = Duration::from_secs(4);

/// Places that news of the program leaves free. One is for an answer of the program, so that a program that always
/// has news does not keep a question waiting. The other one is for what the host answers by itself.
const NOT_FOR_NEWS: u8 = 2;
/// So many more stay free while the phone pairs. For the key of the phone, the host sends two packets at once.
const FOR_PAIRING: u8 = 1;
/// The least that each phone needs: a message of the program, an answer, and one from the host. Or an answer and
/// the two packets of a pairing. Each message fits into one packet, see [`MOST_LIMIT`](crate::MOST_LIMIT).
const LEAST: u8 = 3;
/// After so many packets from the controller, a report that was there before must have been among them.
pub(crate) const MOST_WAITING: u8 = 64;
/// So many messages without an answer are never the reason for not reading a question.
const FOR_QUESTIONS: u8 = 2;

/// What one phone may have at most.
#[derive(Clone, Copy)]
pub(crate) struct Limits {
    pub phones: u8,
    /// How many messages about values the program has not read.
    pub unread: u8,
    /// How many packets the controller has room for, for all phones together.
    pub places: u8,
}

impl Limits {
    /// How many packets of one phone the controller may hold.
    fn most(&self) -> u8 {
        (self.places / self.phones.max(1)).max(LEAST)
    }
}

/// The packets of one phone.
#[derive(Clone, Copy)]
pub(crate) struct Packets {
    /// How many the controller has.
    pub held: u8,
    /// Since when it has them, or when the phone last took one.
    since: Instant,
    /// At the last look, it had taken nothing for too long, as far as the host had read the reports.
    pub is_late: bool,
    /// The program has sent something since the host last had its turn, so it is still in the queue.
    pub is_queued: bool,
    /// Messages about values that the program has not read.
    unread: u8,
}

/// What happens to a message about values from a phone.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Message {
    Passes,
    /// It wants no answer, so it can be dropped.
    Lost,
    /// Bluetooth allows one question at a time. This phone does not keep to that.
    TooMany,
}

impl Packets {
    pub const NONE: Self = Self {
        held: 0,
        since: Instant::MIN,
        is_late: false,
        is_queued: false,
        unread: 0,
    };

    /// Whether the program may send one more message.
    pub fn has_room(&self, limits: &Limits, is_answer: bool, is_pairing: bool) -> bool {
        let free = NOT_FOR_NEWS - u8::from(is_answer) + if is_pairing { FOR_PAIRING } else { 0 };
        !self.is_queued && self.held.saturating_add(free) < limits.most()
    }

    pub fn is_full(&self, limits: &Limits) -> bool {
        self.held >= limits.most()
    }

    /// The controller has got one more.
    pub fn add(&mut self, now: Instant) {
        if self.held == 0 {
            self.since = now;
        }
        self.held = self.held.saturating_add(1);
    }

    /// The phone has taken some.
    pub fn taken(&mut self, count: u16, now: Instant) {
        let count = u8::try_from(count).unwrap_or(u8::MAX);
        self.held = self.held.saturating_sub(count);
        self.since = now;
    }

    /// When it has taken nothing for too long.
    pub fn until(&self) -> Option<Instant> {
        (self.held > 0).then(|| self.since + LONGEST_HOLD)
    }

    pub fn arrives(&mut self, wants_answer: bool, limits: &Limits) -> Message {
        let room = match wants_answer {
            true => limits.unread,
            false => limits.unread.saturating_sub(FOR_QUESTIONS),
        };
        if self.unread < room {
            self.unread += 1;
            Message::Passes
        } else if wants_answer {
            Message::TooMany
        } else {
            Message::Lost
        }
    }

    /// The program has read one, or there is none left.
    pub fn read(&mut self, was_last: bool) {
        self.unread = match was_last {
            true => 0,
            false => self.unread.saturating_sub(1),
        };
    }
}

/// The phone has got what the device told it, and says so. The host keeps this to itself.
pub(crate) const CONFIRMS: u8 = 0x1E;

/// Whether the host passes a message about values of this kind on to the program, and whether it wants an
/// answer. It answers all others by itself.
pub(crate) fn wants_answer(kind: u8) -> Option<bool> {
    match kind {
        0x04 | 0x06 | 0x08 | 0x0A | 0x0C | 0x10 | 0x12 | 0x16 | 0x18 | 0x20 => Some(true),
        0x52 => Some(false),
        _ => None,
    }
}
