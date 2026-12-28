//! The driver on simulated registers: a UART with both FIFOs, its events, and the chip faults that
//! matter.

use core::cell::{Cell, RefCell};
use std::{collections::VecDeque, vec, vec::Vec};

use super::{
    BAUDS, BUFFER, Config, Lost, Parity, Port, Taken,
    buffer::{Buffer, GAPS},
    line::{self, ENOUGH, FIFO, LOW, Registers, SEND_AT_MOST, Sender, Woken, event::*, offset::*},
};

struct Simulated {
    registers: RefCell<[u32; 32]>,
    raw: Cell<u32>,
    received: RefCell<VecDeque<u8>>,
    /// Where the FIFOs start in the memory that all UARTs share.
    receive_at: Cell<u32>,
    unsent: RefCell<VecDeque<u8>>,
    send_at: Cell<u32>,
    /// The sender still has a byte in its shift register.
    sending: Cell<bool>,
    /// It has reported the end, but it still makes the second stop bit.
    ending: Cell<bool>,
    sent: RefCell<Vec<u8>>,
    /// Chip fault 3.17: the numbers of bytes are one too small.
    wrong_count: Cell<bool>,
    /// Comes in as soon as the handler has taken this many more bytes: a byte, and whether it is
    /// damaged.
    meanwhile: RefCell<Vec<(usize, u8, bool)>>,
}

impl Simulated {
    /// As after a reset, but with something in the receiver.
    fn new() -> Self {
        let registers = RefCell::new([0; 32]);
        registers.borrow_mut()[IDLE / 4] = 0x100 << 10 | 0x100;
        Self {
            registers,
            raw: Cell::new(FRAME | FULL),
            received: RefCell::new(VecDeque::from(vec![0xEE; 3])),
            receive_at: Cell::new(100),
            unsent: RefCell::new(VecDeque::new()),
            send_at: Cell::new(77),
            sending: Cell::new(false),
            ending: Cell::new(false),
            sent: RefCell::new(vec![]),
            wrong_count: Cell::new(false),
            meanwhile: RefCell::new(vec![]),
        }
    }

    fn ready(config: Config) -> Self {
        let uart = Self::new();
        line::set_up(&uart, &config, true);
        uart
    }

    fn raise(&self, events: u32) {
        self.raw.set(self.raw.get() | events);
    }

    fn receive(&self, byte: u8) {
        let mut fifo = self.received.borrow_mut();
        if fifo.len() == FIFO as usize {
            // The new byte takes the place of the oldest.
            fifo.pop_front();
            fifo.push_back(byte);
            self.raise(OVERFLOW);
        } else {
            fifo.push_back(byte);
        }
        drop(fifo);
        self.keep_levels();
    }

    fn receive_all(&self, bytes: impl IntoIterator<Item = u8>) {
        bytes.into_iter().for_each(|byte| self.receive(byte));
    }

    fn pause(&self) {
        if !self.received.borrow().is_empty() {
            self.raise(PAUSE);
        }
    }

    /// Events that are true for as long as there are so many bytes.
    fn keep_levels(&self) {
        let config = self.registers.borrow()[CONFIG1 / 4];
        if self.received.borrow().len() as u32 >= config & 0x7F {
            self.raise(FULL);
        }
        if (self.unsent.borrow().len() as u32) < config >> 8 & 0x7F {
            self.raise(SEND_LOW);
        }
    }

    /// The sender takes the next byte. The event at the end comes when there is none.
    fn send_one(&self) {
        let next = self.unsent.borrow_mut().pop_front();
        match next {
            Some(byte) => {
                self.sent.borrow_mut().push(byte);
                self.send_at.set(self.send_at.get() + 1);
                self.sending.set(true);
            }
            None if self.sending.replace(false) => self.raise(SENT),
            None => {}
        }
        self.keep_levels();
    }

    /// Calls the handler if there is an interrupt.
    fn interrupt(&self, buffer: &Buffer) -> Option<Woken> {
        (self.read(INT_STATUS) != 0).then(|| line::handle(self, buffer))
    }

    fn register(&self, offset: usize) -> u32 {
        self.registers.borrow()[offset / 4]
    }
}

fn addresses(start: u32, count: usize) -> u32 {
    // The memory has 1024 bytes, and each FIFO goes round in its own 128.
    let place = |n: u32| 3 * FIFO + n % FIFO;
    place(start) << 2 | place(start + count as u32) << 13
}

impl Registers for Simulated {
    fn read(&self, offset: usize) -> u32 {
        let (received, unsent) = (self.received.borrow().len(), self.unsent.borrow().len());
        match offset {
            INT_RAW => self.raw.get(),
            INT_STATUS => self.raw.get() & self.register(INT_ENABLE),
            STATUS => {
                let count = |n: usize| {
                    let wrong = self.wrong_count.get() && n > 1;
                    (n - usize::from(wrong)) as u32
                };
                count(received)
                    | count(unsent) << 16
                    | u32::from(self.sending.get() || unsent != 0) << 24
                    | if self.ending.get() { 14 << 24 } else { 0 }
            }
            RECEIVE_ADDRESSES => addresses(self.receive_at.get(), received),
            SEND_ADDRESSES => addresses(self.send_at.get(), unsent),
            INT_CLEAR => panic!("can only be written"),
            _ => self.register(offset),
        }
    }

    fn write(&self, offset: usize, value: u32) {
        match offset {
            INT_CLEAR => {
                self.raw.set(self.raw.get() & !value);
                if value & PAUSE != 0 {
                    // It stays until the FIFO is empty.
                    self.pause();
                }
                self.keep_levels();
            }
            INT_RAW | INT_STATUS | STATUS | SEND_ADDRESSES | RECEIVE_ADDRESSES => {
                panic!("can only be read")
            }
            _ => self.registers.borrow_mut()[offset / 4] = value,
        }
    }

    fn take_byte(&self) -> u8 {
        let byte = self.received.borrow_mut().pop_front();
        self.receive_at.set(self.receive_at.get() + 1);
        for (left, new, damaged) in self.meanwhile.borrow_mut().iter_mut() {
            *left = left.wrapping_sub(1);
            if *left == 0 {
                self.receive(*new);
                if *damaged {
                    self.raise(PARITY);
                }
            }
        }
        byte.expect("only takes a byte that is there")
    }

    fn put_byte(&self, byte: u8) {
        let mut unsent = self.unsent.borrow_mut();
        assert!(unsent.len() < SEND_AT_MOST as usize, "the sender is full");
        unsent.push_back(byte);
    }
}

fn config() -> Config {
    Config::new(115_200, Parity::None, 1)
}

/// Everything up to the next gap.
fn bytes(buffer: &Buffer) -> Vec<u8> {
    let mut all = [0; BUFFER];
    match buffer.take(&mut all) {
        Taken::Bytes(count) => all[..count].to_vec(),
        Taken::Nothing => vec![],
        gap => panic!("{gap:?} instead of bytes"),
    }
}

fn gap(buffer: &Buffer) -> Lost {
    match buffer.take(&mut [0; 9]) {
        Taken::Gap(lost) => lost,
        other => panic!("{other:?} instead of a gap"),
    }
}

const NONE: Lost = Lost {
    buffer_full: 0,
    fifo_full: 0,
    damaged: 0,
};

#[test]
fn every_speed_is_close() {
    for baud in BAUDS {
        let sixteenths = line::sixteenths(baud);
        // The whole part of the register has 20 bits.
        assert!(sixteenths >> 4 < 1 << 20);
        let real = 80_000_000.0 * 16.0 / f64::from(sixteenths);
        let wrong = (real / f64::from(baud) - 1.0).abs();
        assert!(wrong < 0.001, "{baud} baud is really {real}");
    }
}

#[test]
fn time_on_the_line() {
    // Start, 8 bits, stop.
    assert_eq!(Config::new(1_000, Parity::None, 1).time_us(1), 10_000);
    assert_eq!(Config::new(1_000, Parity::Odd, 2).time_us(3), 36_000);
    assert_eq!(config().time_us(1), 87);
    assert_eq!(config().time_us(0), 0);
    assert_eq!(
        Config::new(300, Parity::Even, 2).time_us(u32::MAX),
        171_798_691_800_000
    );
}

#[test]
fn refuses_other_settings() {
    let refused = |baud, stop_bits| {
        std::panic::catch_unwind(|| Config::new(baud, Parity::None, stop_bits)).is_err()
    };
    assert!(refused(299, 1) && refused(921_601, 1) && refused(0, 1));
    assert!(refused(9_600, 0) && refused(9_600, 3));
    assert!(!refused(300, 1) && !refused(921_600, 2));
}

#[test]
fn sets_up_speed_and_frame() {
    // The bits as the manual has them, in registers 19.6, 19.9 and 19.18.
    let one = Simulated::ready(Config::new(9_600, Parity::None, 1));
    // 80 MHz / 9600 is 8333 and 5.3 sixteenths.
    assert_eq!(one.register(CLOCK_DIVIDER), 5 << 20 | 8_333);
    assert_eq!(one.register(CONFIG0), 1 << 27 | 1 << 4 | 3 << 2);
    assert_eq!(one.register(RS485), 0);
    assert_eq!(one.register(IDLE), 0x100, "no pause before a new text");
    let even = Simulated::ready(Config::new(300, Parity::Even, 2));
    assert_eq!(even.register(CONFIG0), 1 << 27 | 1 << 4 | 3 << 2 | 2);
    assert_eq!(even.register(RS485), 1 << 2);
    let odd = Simulated::ready(Config::new(300, Parity::Odd, 1));
    assert_eq!(odd.register(CONFIG0) & 3, 3);
}

#[test]
fn starts_empty_and_quiet() {
    let uart = Simulated::ready(config());
    let buffer = Buffer::new();
    assert_eq!(uart.received.borrow().len(), 0);
    assert_eq!(uart.interrupt(&buffer), None);
    uart.receive(7);
    uart.pause();
    assert!(uart.interrupt(&buffer).is_some());

    // Without a pin to receive, nothing interrupts.
    let deaf = Simulated::new();
    line::set_up(&deaf, &config(), false);
    deaf.receive_all(0..100);
    deaf.pause();
    assert_eq!(deaf.interrupt(&buffer), None);
}

#[test]
fn broken_hardware_does_not_hang_the_start() {
    struct Stuck;
    impl Registers for Stuck {
        fn read(&self, _: usize) -> u32 {
            u32::MAX
        }
        fn write(&self, _: usize, _: u32) {}
        fn take_byte(&self) -> u8 {
            0
        }
        fn put_byte(&self, _: u8) {}
    }
    line::set_up(&Stuck, &config(), true);
}

#[test]
fn receives_every_byte_in_order() {
    let uart = Simulated::ready(config());
    let buffer = Buffer::new();
    let mut got = vec![];
    // Often enough that every counter goes round.
    for round in 0..50 {
        uart.receive_all(0..=63);
        let woken = uart.interrupt(&buffer).expect("half full");
        assert!(woken.reader && !woken.writer);
        uart.receive(round);
        assert_eq!(uart.interrupt(&buffer), None, "one byte is not worth it");
        uart.pause();
        assert!(uart.interrupt(&buffer).is_some(), "but after a pause it is");
        assert_eq!(uart.interrupt(&buffer), None);
        got.extend(bytes(&buffer));
    }
    let wanted: Vec<u8> = (0..50).flat_map(|round| (0..=63).chain([round])).collect();
    assert_eq!(got, wanted);
    assert_eq!(buffer.take(&mut [0]), Taken::Nothing);
}

#[test]
fn a_full_fifo_is_not_an_empty_one() {
    for wrong in [false, true] {
        let uart = Simulated::ready(config());
        uart.wrong_count.set(wrong);
        let buffer = Buffer::new();
        uart.receive_all(0..FIFO as u8);
        uart.interrupt(&buffer);
        assert_eq!(bytes(&buffer), (0..FIFO as u8).collect::<Vec<_>>());
    }
}

#[test]
fn a_wrong_count_of_the_chip_loses_nothing() {
    let uart = Simulated::ready(config());
    uart.wrong_count.set(true);
    let buffer = Buffer::new();
    for count in 1..=40 {
        uart.receive_all(0..count);
        uart.pause();
        uart.interrupt(&buffer);
        assert_eq!(bytes(&buffer), (0..count).collect::<Vec<_>>());
        assert_eq!(uart.received.borrow().len(), 0);
    }
}

#[test]
fn a_late_interrupt_is_reported_once() {
    let uart = Simulated::ready(config());
    let buffer = Buffer::new();
    uart.receive_all([1; 10]);
    uart.pause();
    uart.interrupt(&buffer);
    uart.receive_all([2; 140]);
    uart.interrupt(&buffer);
    uart.receive_all([3; 5]);
    uart.pause();
    uart.interrupt(&buffer);
    // First what came before, then the gap, then what came after. Nothing twice.
    assert_eq!(bytes(&buffer), [1; 10]);
    assert_eq!(
        gap(&buffer),
        Lost {
            fifo_full: 1,
            ..NONE
        }
    );
    assert_eq!(bytes(&buffer), [3; 5]);
    assert_eq!(buffer.take(&mut [0]), Taken::Nothing);
}

#[test]
fn a_fifo_that_runs_over_in_the_handler_is_noticed() {
    let uart = Simulated::ready(config());
    let buffer = Buffer::new();
    uart.receive_all([1; FIFO as usize]);
    // Two bytes come in before the handler has taken any more.
    *uart.meanwhile.borrow_mut() = vec![(1, 9, false), (1, 9, false)];
    uart.interrupt(&buffer);
    let lost = gap(&buffer);
    assert_eq!((lost.fifo_full, lost.buffer_full), (1, 0));
}

#[test]
fn damaged_bytes_are_never_handed_out() {
    for kind in [PARITY, FRAME, PARITY | FRAME] {
        let uart = Simulated::ready(config());
        let buffer = Buffer::new();
        uart.receive_all([1; 70]);
        uart.interrupt(&buffer);
        // The chip does not say which of these it is, so none of them counts.
        uart.receive_all([2, 0xBD, 2]);
        uart.raise(kind);
        assert!(uart.interrupt(&buffer).expect("at once").reader);
        uart.receive(3);
        uart.pause();
        uart.interrupt(&buffer);
        assert_eq!(bytes(&buffer), [1; 70]);
        assert_eq!(gap(&buffer), Lost { damaged: 3, ..NONE });
        assert_eq!(bytes(&buffer), [3]);
    }
}

#[test]
fn damage_during_the_handler_is_noticed() {
    let buffer = Buffer::new();
    for after in 1..=64 {
        let uart = Simulated::ready(config());
        uart.receive_all([1; 64]);
        *uart.meanwhile.borrow_mut() = vec![(after, 0xBD, true)];
        while uart.interrupt(&buffer).is_some() {}
        let good = if after == 1 { vec![] } else { bytes(&buffer) };
        assert!(good.iter().all(|&byte| byte == 1), "after {after}");
        assert_eq!(gap(&buffer).damaged as usize, 65 - good.len());
        assert_eq!(buffer.take(&mut [0]), Taken::Nothing);
    }
}

#[test]
fn an_error_without_a_byte_counts_too() {
    let uart = Simulated::ready(config());
    let buffer = Buffer::new();
    uart.raise(FRAME);
    uart.interrupt(&buffer);
    assert_eq!(uart.interrupt(&buffer), None);
    assert_eq!(gap(&buffer), Lost { damaged: 1, ..NONE });
}

#[test]
fn a_program_that_is_too_slow_hears_what_it_missed() {
    let uart = Simulated::ready(config());
    let buffer = Buffer::new();
    let text: Vec<u8> = (0..BUFFER + 100).map(|n| (n % 251) as u8).collect();
    for part in text.chunks(64) {
        uart.receive_all(part.iter().copied());
        uart.pause();
        uart.interrupt(&buffer);
    }
    let mut first = [0; 1];
    assert_eq!(buffer.take(&mut first), Taken::Bytes(1));
    // Now there is room for one, but it is behind the gap.
    uart.receive_all([200, 201]);
    uart.pause();
    uart.interrupt(&buffer);
    let rest = bytes(&buffer);
    assert_eq!([&first[..], &rest].concat(), text[..BUFFER]);
    let lost = |buffer_full| Lost {
        buffer_full,
        ..NONE
    };
    assert_eq!(gap(&buffer), lost(100));
    assert_eq!(bytes(&buffer), [200]);
    assert_eq!(gap(&buffer), lost(1));
    assert_eq!(buffer.take(&mut [0]), Taken::Nothing);
}

#[test]
fn many_gaps_stay_in_their_places() {
    let buffer = Buffer::new();
    for n in 0..GAPS as u8 {
        buffer.store(n);
        buffer.damaged(1);
        buffer.damaged(2);
        buffer.overflowed();
    }
    // There is no place for a ninth gap. So nothing is stored behind the eighth until the program
    // has seen the first, and what is dropped is counted there.
    buffer.store(98);
    buffer.damaged(4);
    buffer.store(99);
    let lost = |buffer_full, damaged| Lost {
        buffer_full,
        damaged,
        fifo_full: 1,
    };
    assert_eq!(bytes(&buffer), [0]);
    assert_eq!(gap(&buffer), lost(0, 3));
    buffer.store(50);
    for n in 1..GAPS as u8 - 1 {
        assert_eq!(bytes(&buffer), [n]);
        assert_eq!(gap(&buffer), lost(0, 3));
    }
    assert_eq!(bytes(&buffer), [GAPS as u8 - 1]);
    assert_eq!(gap(&buffer), lost(2, 7));
    assert_eq!(bytes(&buffer), [50]);
    assert_eq!(buffer.take(&mut [0]), Taken::Nothing);
}

/// Any order of bytes, errors and reads. Every byte that came is either handed out in its place, or
/// it is in the gap where it is missing.
#[test]
fn nothing_is_ever_missing_without_a_word() {
    let mut seed = 1u32;
    let mut random = |below: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % below
    };
    let buffer = Buffer::new();
    let (mut next, mut wanted) = (0u32, 0u32);
    let mut gaps = 0;
    for _ in 0..20_000 {
        for _ in 0..random(90) {
            // Each byte is its number, so a gap that nobody reported shows.
            buffer.store(next as u8);
            next += 1;
        }
        if random(3) == 0 {
            let count = 1 + random(20);
            buffer.damaged(count);
            next += count;
        }
        for _ in 0..random(4) {
            let mut some = [0; 64];
            let size = 1 + random(64) as usize;
            match buffer.take(&mut some[..size]) {
                Taken::Nothing => assert_eq!(wanted, next),
                Taken::Bytes(count) => {
                    assert!(count > 0);
                    for &byte in &some[..count] {
                        assert_eq!(byte, wanted as u8);
                        wanted += 1;
                    }
                }
                Taken::Gap(lost) => {
                    assert_ne!(lost, NONE);
                    wanted += lost.damaged + lost.buffer_full;
                    gaps += 1;
                }
            }
        }
    }
    assert!(gaps > 1_000);
}

#[test]
fn clearing_forgets_bytes_and_gaps() {
    let buffer = Buffer::new();
    buffer.store(1);
    buffer.overflowed();
    buffer.store(2);
    buffer.clear();
    assert_eq!(buffer.take(&mut [0]), Taken::Nothing);
    buffer.store(3);
    assert_eq!(bytes(&buffer), [3]);
}

#[test]
fn an_empty_buffer_of_the_program_takes_nothing() {
    let buffer = Buffer::new();
    buffer.store(1);
    assert_eq!(buffer.take(&mut []), Taken::Bytes(0));
    assert_eq!(bytes(&buffer), [1]);
}

#[test]
fn sends_long_texts_in_few_parts() {
    let uart = Simulated::ready(config());
    uart.wrong_count.set(true);
    let buffer = Buffer::new();
    let text: Vec<u8> = (0..1000).map(|n| (n % 253) as u8).collect();
    let (mut rest, mut waits) = (&text[..], 0);
    while !rest.is_empty() {
        let count = line::send(&uart, rest);
        if count > 0 {
            rest = &rest[count..];
            continue;
        }
        waits += 1;
        line::listen(&uart, SEND_LOW);
        let woken = loop {
            if let Some(woken) = uart.interrupt(&buffer) {
                break woken;
            }
            uart.send_one();
        };
        assert!(woken.writer && !woken.reader);
        assert_eq!(uart.interrupt(&buffer), None, "comes once");
    }
    assert!(waits <= text.len().div_ceil(ENOUGH), "{waits} waits");
    while !uart.unsent.borrow().is_empty() {
        uart.send_one();
    }
    assert_eq!(*uart.sent.borrow(), text);
}

#[test]
fn fills_no_more_than_there_is_room() {
    let uart = Simulated::ready(config());
    assert_eq!(line::fill(&uart, &[5; 300]), SEND_AT_MOST as usize);
    assert_eq!(line::unsent(&uart), SEND_AT_MOST);
    assert_eq!(line::fill(&uart, &[6]), 0);
    uart.send_one();
    assert_eq!(line::fill(&uart, &[6, 7]), 1);
    const { assert!(LOW + ENOUGH as u32 <= SEND_AT_MOST) };
}

/// On a slow line, room for many takes longer than a program may want to wait. The driver takes less
/// then: 200 bytes at 2400 baud and a limit of 200 ms, which is the time of 48 bytes.
#[test]
fn a_slow_line_takes_what_fits_when_the_time_is_over() {
    let uart = Simulated::ready(config());
    let text = [7; 200];
    let first = line::send(&uart, &text);
    assert_eq!(first, SEND_AT_MOST as usize);
    (0..48).for_each(|_| uart.send_one());
    assert_eq!(line::send(&uart, &text[first..]), 0, "not enough room yet");
    assert_eq!(line::fill(&uart, &text[first..]), 48);
}

#[test]
fn sent_means_the_last_bit() {
    let uart = Simulated::ready(config());
    let buffer = Buffer::new();
    assert_eq!(line::sender(&uart), Sender::Idle);
    assert_eq!(line::send(&uart, &[1, 2]), 2);
    assert_eq!(line::sender(&uart), Sender::Sending);
    line::listen(&uart, SENT);
    uart.send_one();
    uart.send_one();
    // The FIFO is empty, but the byte is still on its way.
    assert_eq!(line::unsent(&uart), 0);
    assert_eq!(line::sender(&uart), Sender::Sending);
    assert!(uart.interrupt(&buffer).is_none());
    uart.send_one();
    assert!(uart.interrupt(&buffer).expect("the end").writer);
    assert_eq!(line::sender(&uart), Sender::Idle);
}

/// The manual does not say if the report can come before the second stop bit is over. It comes only
/// once, so nobody may wait for it again.
#[test]
fn an_end_that_is_reported_before_the_sender_is_idle() {
    let uart = Simulated::ready(config());
    let buffer = Buffer::new();
    line::send(&uart, &[1]);
    line::listen(&uart, SENT);
    uart.send_one();
    uart.ending.set(true);
    uart.send_one();
    assert!(uart.interrupt(&buffer).expect("the end").writer);
    // However often it looks.
    assert_eq!(line::sender(&uart), Sender::Ending);
    assert_eq!(line::sender(&uart), Sender::Ending);
    uart.ending.set(false);
    assert_eq!(line::sender(&uart), Sender::Idle);

    // The next bytes have an end of their own.
    line::send(&uart, &[2]);
    uart.send_one();
    assert_eq!(line::sender(&uart), Sender::Sending);
    // Also if the report of earlier ones comes in between.
    line::send(&uart, &[3, 4]);
    uart.raise(SENT);
    assert_eq!(line::sender(&uart), Sender::Sending);
    uart.send_one();
    uart.send_one();
    assert_eq!(line::sender(&uart), Sender::Sending);
}

#[test]
fn an_end_before_listening_is_not_missed() {
    let uart = Simulated::ready(config());
    line::send(&uart, &[1]);
    assert_eq!(line::sender(&uart), Sender::Sending);
    uart.send_one();
    uart.send_one();
    line::listen(&uart, SENT);
    assert!(uart.interrupt(&Buffer::new()).is_some());
}

#[test]
fn the_sender_does_not_disturb_the_receiver() {
    let uart = Simulated::ready(config());
    let buffer = Buffer::new();
    line::listen(&uart, SEND_LOW | FULL);
    uart.receive_all([4; 64]);
    uart.keep_levels();
    let woken = uart.interrupt(&buffer).expect("both");
    assert!(woken.reader && woken.writer);
    assert_eq!(uart.register(INT_ENABLE), RECEIVE);
    assert_eq!(bytes(&buffer).len(), 64);
    // And no one can turn off the receiver by asking for its events.
    line::forget(&uart, FULL | OVERFLOW);
    uart.raise(OVERFLOW);
    line::forget(&uart, OVERFLOW);
    assert_ne!(uart.raw.get() & OVERFLOW, 0);
}

#[test]
fn the_two_ports_share_nothing() {
    assert_ne!(Port::One.base(), Port::Two.base());
    assert_ne!(Port::One.signal(), Port::Two.signal());
    assert_ne!(Port::One.peripheral(), Port::Two.peripheral());
}
