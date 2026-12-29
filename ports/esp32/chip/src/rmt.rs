//! The remote control peripheral (RMT), which pulse capture and 1-Wire share: who has which of its
//! eight channels, its registers, and its one interrupt.
//!
//! A channel sends or receives a list of levels: 15 bits say how many steps a level lasts, and one
//! bit whether it is high. A level of 0 steps is the end. A receiver starts with the first edge, and
//! writes the end once the line has not changed for long enough.
//!
//! Measured on an ESP32 of revision 3.1, because the manual does not say it:
//!
//! - A receiver that has begun goes on when its enable bit is cleared, until the line is quiet for as
//!   long as was set up. It then takes the rest of that signal for the next one, or, with a full
//!   memory, misses all of the next one.
//! - A shorter idle time counts at once, also for the level that has begun. The receiver ended 0.1 to
//!   4.2 us after it was set.
//! - With a full memory, it stores nothing more and reports an error. At the end of the signal it also
//!   reports the end. A signal that fills the last word with its end reports both, and is whole.
//! - It writes two levels at a time. If the end is the first of the two, the second has no meaning.
//! - Started within a level, with only one more edge before the end, it writes the end into the second
//!   half of the word, and leaves the length of an earlier signal in the first one. Then both halves
//!   have the same level, which they never have otherwise.
//! - After the end it goes on with the next signal, behind the first one. So the first one stays.
//! - **A read of the memory destroys the word that it reads**, if a receiver of any channel writes at
//!   that moment. The word then holds what the program last wrote to the block, and the read returns
//!   the word that was read before. A sender does no such harm to a read, and neither do writes of the
//!   program.
//!   A receiver writes 246 to 300 cycles of 240 MHz after an edge, and when a signal is over. So
//!   [`Rmt::levels`] reads only when no other receiver can write.
//! - **A receiver destroys a word that a sender takes from its memory**, if it writes the end of its
//!   signal at that moment, and if its channel has the higher number. The word is 0 then, which is the
//!   end, so the rest is never sent. With the lower number it did no harm. So the senders have the
//!   highest channels, see [`ONE_WIRE`].
//!
//! Source: ESP32 Technical Reference Manual 5.9, table 6.9-1 and chapter 30, and for the states of a
//! channel `rmt_reg.h` of ESP-IDF 5.4.

use crate::block::Block;

#[cfg(test)]
pub(crate) mod simulated;

pub const BASE: usize = 0x3FF5_6000;
/// The memory of channel 0. The others follow.
pub const MEMORY: usize = 0x3FF5_6800;
/// Words of memory that each channel has. A word holds two levels.
pub const WORDS: usize = 64;

/// A channel, with its own memory and that of the channels right after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channel {
    pub number: u8,
    /// How many channels' memory it uses. The others cannot be used then.
    pub blocks: u8,
}

/// Of each pulse input: it receives up to 256 levels.
pub const PULSES: [Channel; 2] = [
    Channel {
        number: 0,
        blocks: 2,
    },
    Channel {
        number: 2,
        blocks: 2,
    },
];

/// Of each 1-Wire bus: the one that sends, and the one that receives. Every sender has a higher number
/// than every receiver, or a receiver could destroy what is sent.
pub const ONE_WIRE: [[Channel; 2]; 2] = [
    [
        Channel {
            number: 6,
            blocks: 1,
        },
        Channel {
            number: 4,
            blocks: 1,
        },
    ],
    [
        Channel {
            number: 7,
            blocks: 1,
        },
        Channel {
            number: 5,
            blocks: 1,
        },
    ],
];

impl Channel {
    /// Of a receiver, in the GPIO matrix.
    pub const fn signal_in(self) -> u32 {
        83 + self.number as u32
    }

    /// Of a sender, in the GPIO matrix.
    pub const fn signal_out(self) -> u32 {
        87 + self.number as u32
    }
}

/// The most steps that one level can have.
pub(crate) const LONGEST: u32 = 0x7FFF;

// Offsets from `BASE`.
const fn config(channel: u8) -> usize {
    0x20 + 8 * channel as usize
}
const fn control(channel: u8) -> usize {
    0x24 + 8 * channel as usize
}
const fn status(channel: u8) -> usize {
    0x60 + 4 * channel as usize
}
const INT_RAW: usize = 0xA0;
const INT_ACTIVE: usize = 0xA4;
const INT_ENABLE: usize = 0xA8;
const INT_CLEAR: usize = 0xAC;
const ACCESS: usize = 0xF0;
/// Of `status`: what the channel does. 0 is nothing, 3 receives, and 4 waits with a full memory for
/// the end of the signal.
const MACHINE: u32 = 7 << 24;
const RECEIVES: u32 = 3 << 24;
/// Of `config`: the longest idle time. No level lasts that long, so it never ends a signal.
const NEVER_IDLE: u32 = 0xFFFF << 8;
/// While another receiver's memory is read, the end of a signal is put off, and its last level goes
/// on. This is how much longer a level can get, in cycles of the 80 MHz clock: 25 us. On the ESP32 it
/// was 11.7 us at most, with nothing in the cache of the flash. Beyond [`LONGEST`], the hardware would
/// count from 0 again, and a long level would look like a very short one. So the idle time has to leave
/// room for this.
pub(crate) const PUT_OFF: u32 = 2000;
/// The word of a channel's memory with the levels `2 * n` and `2 * n + 1`.
const fn word(channel: u8, n: usize) -> usize {
    MEMORY - BASE + 4 * (WORDS * channel as usize + n)
}

/// Of `ACCESS`: the memory is read and written where it is, and not through a FIFO.
const DIRECT: u32 = 1 << 0;

// Of `control`.
const SEND: u32 = 1 << 0;
const RECEIVE: u32 = 1 << 1;
const WRITE_FROM_START: u32 = 1 << 2;
const READ_FROM_START: u32 = 1 << 3;
const RECEIVER_HAS_MEMORY: u32 = 1 << 5;
const FILTER_ON: u32 = 1 << 7;
/// The clock is the 80 MHz one, divided by what `config` says.
const FAST_CLOCK: u32 = 1 << 17;
const REST_HIGH: u32 = 1 << 18;
const REST_DRIVES: u32 = 1 << 19;

/// How often to look whether a receiver has ended. Each look takes more than 0.1 us, and it needs
/// 4.2 us at most.
const LOOKS: u32 = 1000;

/// Pulses of fewer cycles of the 80 MHz clock are ignored: 1 us.
const FILTER: u32 = 80;

/// Cycles of 240 MHz without an edge, after which no receiver writes a level any more.
const QUIET: u32 = 330;
/// A word has to be read this soon after the pins were looked at, in cycles of 240 MHz. An edge that
/// comes after the look is written later than that.
const SOON: u32 = 150;
/// How many words are read, and how many cycles go by at most, while interrupts wait: 5 us.
const AT_ONCE: usize = 4;
const MASKED: u32 = 1200;
/// How often to try, which is 1 ms. A line that never rests for `QUIET` fills the memory of its
/// receiver sooner, which then writes nothing, or it is so fast that the filter keeps it out.
const TRIES: u32 = 200;

/// What `INT_RAW` shows of a channel.
const fn sent(channel: u8) -> u32 {
    1 << (3 * channel)
}
const fn received(channel: u8) -> u32 {
    2 << (3 * channel)
}
const fn failed(channel: u8) -> u32 {
    4 << (3 * channel)
}

/// One level of a signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Level {
    pub high: bool,
    pub steps: u32,
}

impl Level {
    pub const END: Self = Self {
        high: true,
        steps: 0,
    };

    const fn bits(self) -> u32 {
        self.steps | (self.high as u32) << 15
    }

    const fn of(bits: u32) -> Self {
        Self {
            high: bits & 1 << 15 != 0,
            steps: bits & LONGEST,
        }
    }
}

/// How far a receiver is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    /// It waits for the first edge, or for the end of the signal.
    Running,
    Ended,
    /// Its memory is full. The signal can be whole nevertheless, if its end was the last that fitted.
    Failed,
}

/// What it takes to read the memory while other receivers run.
pub(crate) trait Memory: Block {
    /// The pin that a receiver listens to, as a bit of [`levels`](Self::levels). 0 if it has none.
    fn pin(&self, channel: u8) -> u64;
    /// The level of every pin now.
    fn levels(&self) -> u64;
    /// Counts at 240 MHz.
    fn now(&self) -> u32;
    /// Nothing comes in between.
    fn masked<R>(&mut self, work: impl FnOnce(&mut Self) -> R) -> R;
}

/// The whole block. Each user only calls the methods for its own channels.
pub(crate) struct Rmt<B>(B);

impl<B: Memory> Rmt<B> {
    /// Once, before anything else. Then the memory needs no FIFO.
    fn set_up(&mut self) {
        self.0.write(ACCESS, DIRECT);
    }

    /// Sets how long a step is, in cycles of 80 MHz from 1 to 255, and after how many steps without
    /// a change a signal is over. The carrier for infrared light is on after a reset, and off now.
    fn configure(&mut self, channel: Channel, divider: u32, idle: u32) {
        debug_assert!(divider <= 0xFF && idle <= 0xFFFF);
        let blocks = u32::from(channel.blocks);
        self.0
            .write(config(channel.number), blocks << 24 | idle << 8 | divider);
    }

    const RECEIVER: u32 = FAST_CLOCK | FILTER << 8 | FILTER_ON;

    /// Waits for a signal from now on, and forgets the last one.
    pub fn receive(&mut self, channel: Channel, divider: u32, idle: u32) {
        let at = control(channel.number);
        self.stop_receiving(channel);
        self.configure(channel, divider, idle);
        // So what the hardware did not write is 0.
        for n in 0..WORDS * usize::from(channel.blocks) {
            self.0.write(word(channel.number, n), 0);
        }
        let ready = Self::RECEIVER | RECEIVER_HAS_MEMORY;
        self.0.write(at, ready | WRITE_FROM_START);
        self.0.write(at, ready);
        self.0
            .write(INT_CLEAR, received(channel.number) | failed(channel.number));
        self.0.write(at, ready | RECEIVE);
    }

    pub fn state(&self, channel: Channel) -> State {
        let events = self.0.read(INT_RAW);
        if events & failed(channel.number) != 0 {
            State::Failed
        } else if events & received(channel.number) != 0 {
            State::Ended
        } else {
            State::Running
        }
    }

    /// Where the receiver writes next. Only good for noticing that it has written something.
    pub fn place(&self, channel: Channel) -> u32 {
        self.0.read(status(channel.number)) & 0x3FF
    }

    /// The receiver writes nothing any more, and the program can read what is there. Ends a signal
    /// that has begun, because the receiver would go on with it at the next start.
    pub fn stop_receiving(&mut self, channel: Channel) {
        let mine = received(channel.number) | failed(channel.number);
        self.0.change(INT_ENABLE, mine, 0);
        self.0.write(control(channel.number), Self::RECEIVER);
        if self.is_idle(channel) {
            return;
        }
        // The level that has begun is longer than one cycle, so the signal is over now.
        self.configure(channel, 1, 1);
        for _ in 0..LOOKS {
            if self.is_idle(channel) {
                return;
            }
        }
    }

    fn is_idle(&self, channel: Channel) -> bool {
        self.0.read(status(channel.number)) & MACHINE == 0
    }

    /// What was received, after [`stop_receiving`](Self::stop_receiving). 0 steps are the end, and
    /// what follows it has no meaning. Reads each word once.
    pub fn levels(&mut self, channel: Channel) -> Levels<'_, B> {
        Levels {
            rmt: self,
            channel,
            next: 0,
            words: [0; AT_ONCE],
        }
    }

    /// Reads the words from `first` on, when no other receiver can write.
    fn copy(&mut self, channel: Channel, first: usize, words: &mut [u32]) {
        let (mut done, mut tries) = (0, 0);
        while done < words.len() {
            let from = word(channel.number, first + done);
            let rest = &mut words[done..];
            let count = self.0.masked(|block| {
                let careful = tries < TRIES;
                read_when_quiet(block, channel, from, rest, careful)
            });
            done += count;
            tries += 1;
        }
    }

    /// The interrupt comes when the signal is over, or if the receiver fails. Once.
    pub fn listen(&mut self, channel: Channel) {
        let mine = received(channel.number) | failed(channel.number);
        self.0.change(INT_ENABLE, 0, mine);
    }

    const SENDER: u32 = FAST_CLOCK | REST_HIGH | REST_DRIVES;

    /// The channel is high from now on, except while it sends.
    pub fn rest(&mut self, channel: Channel, divider: u32) {
        self.configure(channel, divider, 0);
        self.0.write(control(channel.number), Self::SENDER);
    }

    /// Sends these levels, which have to fit into the memory with an end behind them.
    pub fn send(&mut self, channel: Channel, levels: impl IntoIterator<Item = Level>) {
        let at = control(channel.number);
        self.0.write(at, Self::SENDER);
        let mut levels = levels.into_iter();
        for n in 0..WORDS {
            let first = levels.next().unwrap_or(Level::END);
            let second = levels.next().unwrap_or(Level::END);
            let bits = first.bits() | second.bits() << 16;
            self.0.write(word(channel.number, n), bits);
            if second.steps == 0 {
                break;
            }
            assert!(n < WORDS - 1, "more levels than the memory holds");
        }
        self.0.write(at, Self::SENDER | READ_FROM_START);
        self.0.write(at, Self::SENDER);
        self.0.write(INT_CLEAR, sent(channel.number));
        self.0.write(at, Self::SENDER | SEND);
    }

    /// For the handler: returns the users whose channels have something to report, one bit each, and
    /// keeps those channels quiet until the next [`listen`](Self::listen).
    fn interrupted(&mut self) -> u32 {
        let events = self.0.read(INT_ACTIVE);
        let (mut users, mut quiet) = (0, 0);
        for (user, channel) in RECEIVERS.into_iter().enumerate() {
            let its = received(channel.number) | failed(channel.number);
            if events & its != 0 {
                users |= 1 << user;
                quiet |= its;
            }
        }
        self.0.change(INT_ENABLE, quiet, 0);
        users
    }
}

/// See [`Rmt::levels`].
pub(crate) struct Levels<'r, B> {
    rmt: &'r mut Rmt<B>,
    channel: Channel,
    next: usize,
    /// The ones around `next`.
    words: [u32; AT_ONCE],
}

impl<B: Memory> Iterator for Levels<'_, B> {
    type Item = Level;

    fn next(&mut self) -> Option<Level> {
        let n = self.next;
        if n == 2 * WORDS * usize::from(self.channel.blocks) {
            return None;
        }
        if n.is_multiple_of(2 * AT_ONCE) {
            self.rmt.copy(self.channel, n / 2, &mut self.words);
        }
        self.next += 1;
        Some(Level::of(self.words[n / 2 % AT_ONCE] >> (16 * (n % 2))))
    }
}

/// Reads words from the offset `from` on, as long as no other receiver can write, and returns how many
/// that were. Must run with interrupts masked.
///
/// An edge on its pin says early enough that a receiver will write. The end of a signal has no edge,
/// so it is put off: meanwhile the idle time of the others is longer than any level.
// In RAM, because the time between the look at the pins and the read must be short.
#[inline(never)]
#[cfg_attr(target_arch = "xtensa", unsafe(link_section = ".rwtext.auris.rmt"))]
fn read_when_quiet<B: Memory>(
    block: &mut B,
    channel: Channel,
    from: usize,
    words: &mut [u32],
    careful: bool,
) -> usize {
    // The setting of each other receiver that can write.
    let mut settings = [0; RECEIVERS.len()];
    let (mut pins, mut alone) = (0, true);
    for (setting, other) in settings.iter_mut().zip(&RECEIVERS) {
        let state = block.read(status(other.number)) & MACHINE;
        let waits = state == 0 && block.read(control(other.number)) & RECEIVE != 0;
        if other.number != channel.number && (state == RECEIVES || waits) {
            *setting = block.read(config(other.number));
            block.write(config(other.number), *setting | NEVER_IDLE);
            pins |= block.pin(other.number);
            alone = false;
        }
    }
    let start = block.now();
    let (mut changed, mut before) = (start, block.levels() & pins);
    let mut count = 0;
    while count < words.len() {
        let look = block.now();
        if look.wrapping_sub(start) > MASKED {
            break;
        }
        let levels = block.levels() & pins;
        if levels != before {
            (changed, before) = (block.now(), levels);
        }
        let quiet = look.wrapping_sub(changed) as i32 > QUIET as i32;
        let safe = quiet && block.now().wrapping_sub(look) < SOON;
        if safe || alone || !careful {
            words[count] = block.read(from + 4 * count);
            count += 1;
        }
    }
    for (setting, other) in settings.iter().zip(&RECEIVERS) {
        if *setting != 0 {
            block.write(config(other.number), *setting);
        }
    }
    count
}

/// The channel that each user listens to: the pulse inputs, and then the 1-Wire buses.
pub const RECEIVERS: [Channel; 4] = [PULSES[0], PULSES[1], ONE_WIRE[0][1], ONE_WIRE[1][1]];

#[cfg(target_arch = "xtensa")]
mod registers {
    use super::{BASE, Memory, Rmt};
    use crate::{
        block::Real,
        cpu,
        interrupt::Source,
        peripheral::{Peripheral, share},
        reg,
    };

    const GPIO: usize = 0x3FF4_4000;
    /// The levels of pins 0 to 31, and of 32 to 39.
    const IN: [usize; 2] = [GPIO + 0x3C, GPIO + 0x40];
    /// One register for each signal that a peripheral takes from a pin. The lowest 6 bits are the pin,
    /// or a fixed level.
    const IN_SOURCE: usize = GPIO + 0x130;

    // Always inline, so that all of it runs from RAM.
    impl Memory for Real {
        #[inline(always)]
        fn pin(&self, channel: u8) -> u64 {
            // SAFETY: only reads which pin a signal comes from. 83 is the first receiver's.
            let source = unsafe { reg::read(IN_SOURCE + 4 * (83 + channel as usize)) } & 0x3F;
            if source < 40 { 1 << source } else { 0 }
        }

        #[inline(always)]
        fn levels(&self) -> u64 {
            // SAFETY: reading the pins has no effect.
            let [low, high] = unsafe { [reg::read(IN[0]), reg::read(IN[1])] };
            u64::from(high) << 32 | u64::from(low)
        }

        #[inline(always)]
        fn now(&self) -> u32 {
            cpu::cycles()
        }

        #[inline(always)]
        fn masked<R>(&mut self, work: impl FnOnce(&mut Self) -> R) -> R {
            cpu::masked(|| work(self))
        }
    }

    /// Turns the block on if nobody has yet. Each driver only uses the channels that are its own.
    pub(crate) fn get() -> Rmt<Real> {
        // SAFETY: `share` turns the clock on, and what the channels share goes through `change`,
        // except for `INT_CLEAR`, where only ones do something.
        let rmt = || Rmt(unsafe { Real::new(BASE) });
        share(Peripheral::Rmt, || rmt().set_up());
        rmt()
    }

    /// What to connect to [`on_interrupt`].
    pub const SOURCE: Source = Source::RMT;

    /// Must run in the handler of [`SOURCE`], and nowhere else. Returns who has something to look
    /// at, one bit for each of [`RECEIVERS`](super::RECEIVERS).
    pub fn on_interrupt() -> u32 {
        // SAFETY: nobody interrupts before `get` has turned the clock on.
        Rmt(unsafe { Real::new(BASE) }).interrupted()
    }
}
#[cfg(target_arch = "xtensa")]
pub(crate) use registers::get;
#[cfg(target_arch = "xtensa")]
pub use registers::{SOURCE, on_interrupt};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_users_share_memory() {
        let mut seen = 0u8;
        for channel in PULSES.iter().chain(ONE_WIRE.as_flattened()) {
            for block in channel.number..channel.number + channel.blocks {
                assert_eq!(seen & 1 << block, 0, "block {block}");
                seen |= 1 << block;
            }
        }
        assert_eq!(seen, 0xFF);
    }

    /// Numbers of the registers in the manual, for the last channel and the last pulse input.
    #[test]
    fn registers_of_the_manual() {
        assert_eq!((config(7), control(7), status(7)), (0x58, 0x5C, 0x7C));
        // 0x3FF5_6800 + 7 * 256 is the memory of channel 7.
        assert_eq!(BASE + word(7, 63), 0x3FF5_6FFC);
        assert_eq!(
            (sent(7), received(5), failed(7)),
            (1 << 21, 1 << 16, 1 << 23)
        );
        assert_eq!(
            (PULSES[1].signal_in(), ONE_WIRE[1][0].signal_out()),
            (85, 94)
        );
    }

    /// Measured on the ESP32: a receiver with a higher number destroys what a sender is about to send.
    #[test]
    fn no_receiver_can_harm_a_sender() {
        for [sender, _] in ONE_WIRE {
            for receiver in RECEIVERS {
                assert!(receiver.number < sender.number);
            }
        }
    }

    #[test]
    fn the_interrupt_finds_whose_it_is() {
        let mut rmt = Rmt(simulated::Chip::default());
        rmt.set_up();
        for (user, channel) in RECEIVERS.into_iter().enumerate() {
            for event in [received(channel.number), failed(channel.number)] {
                rmt.0.raise(event);
                assert_eq!(rmt.interrupted(), 0, "nobody listens");
                rmt.listen(channel);
                assert_eq!(rmt.interrupted(), 1 << user);
                assert_eq!(rmt.interrupted(), 0, "it stays quiet after that");
                rmt.0.clear();
            }
        }
        // Two at once, and a third one listens on.
        for channel in &RECEIVERS[..3] {
            rmt.listen(*channel);
        }
        rmt.0
            .raise(received(RECEIVERS[0].number) | received(RECEIVERS[1].number));
        assert_eq!(rmt.interrupted(), 0b11);
        rmt.0.raise(received(RECEIVERS[2].number));
        assert_eq!(rmt.interrupted(), 0b100);
    }
}
