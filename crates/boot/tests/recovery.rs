//! Brings a new program to simulated flash when no slot can start, with breaks everywhere.

mod sim;

use auris_boot::{
    recovery::{MAX_REPLY, MAX_REQUEST, Next, PART, Reason, Recovery, Reply, Request, next},
    *,
};
use sha2::{Digest, Sha256};
use sim::{DAMAGE, Op, PowerCut, SECTOR, Sim};

const FLASH: usize = 0xB000;
const TARGET: u32 = 7;
/// Slots in the middle, so that writes on both sides of them would show.
const TWO: Layout = Layout {
    slot_a: 0x3000,
    slot_b: Some(SlotB {
        start: 0x6000,
        selection: [0x1000, 0x2000],
    }),
    slot_size: 0x3000,
    sector_size: SECTOR as u32,
    target: TARGET,
};
const ONE: Layout = Layout {
    slot_b: None,
    ..TWO
};
const LENGTH: u32 = 5000;

fn body(version: u16) -> Vec<u8> {
    (0..LENGTH)
        .map(|i| (i.wrapping_mul(31) >> 3) as u8 ^ version as u8)
        .collect()
}

fn record(version: u16) -> ImageRecord {
    ImageRecord {
        target: TARGET,
        length: LENGTH,
        version: [0, version, 0],
        sha256: Sha256::digest(body(version)).into(),
    }
}

/// A whole program, as another cable would write it.
fn write(f: &mut Sim, layout: &Layout, slot: Slot, version: u16) {
    let region = layout.slot_region(slot);
    f.data[region.start as usize..region.end as usize].fill(0xFF);
    let (at, record_at) = (region.start as usize, layout.image_record(slot) as usize);
    f.data[at..at + LENGTH as usize].copy_from_slice(&body(version));
    f.data[record_at..record_at + IMAGE_RECORD_LEN].copy_from_slice(&record(version).to_bytes());
}

/// Everything holds something, and the program in each slot has one wrong bit.
fn damaged(layout: &Layout) -> Sim {
    let mut f = Sim::new(FLASH);
    for (i, byte) in f.data.iter_mut().enumerate() {
        *byte = (i * 7) as u8;
    }
    for &slot in layout.slots() {
        write(&mut f, layout, slot, 1);
        f.data[layout.slot(slot) as usize + 4500] ^= 0x10;
    }
    f
}

fn bytes(write: impl FnOnce(&mut dyn FnMut(&[u8]))) -> Vec<u8> {
    let mut bytes = Vec::new();
    write(&mut |part| bytes.extend_from_slice(part));
    bytes
}

/// A device in recovery, which can lose its power or its cable.
struct Device<'a> {
    flash: &'a mut Sim,
    recovery: Recovery,
    /// How many requests get through before the cable goes.
    left: usize,
    repeat: bool,
}

/// The cable or the power has gone.
#[derive(Debug, PartialEq)]
struct Gone;

impl<'a> Device<'a> {
    fn new(flash: &'a mut Sim, layout: &Layout) -> Self {
        Self {
            flash,
            recovery: Recovery::new(layout, 1),
            left: usize::MAX,
            repeat: false,
        }
    }

    fn ask(&mut self, request: Request) -> Result<Reply, Gone> {
        self.left = self.left.checked_sub(1).ok_or(Gone)?;
        let message = bytes(|put| request.write(put));
        let mut reply = None;
        for _ in 0..1 + usize::from(self.repeat) {
            reply = self.recovery.answer(self.flash, request.kind(), &message);
        }
        let reply = reply.expect("every request has a reply");
        if self.flash.left.is_some() && reply == Reply::Refused(Reason::Flash) {
            // It was the power, and nobody would hear this reply.
            return Err(Gone);
        }
        let message = bytes(|put| reply.write(put));
        assert!(message.len() <= MAX_REPLY);
        assert_eq!(Reply::read(reply.kind(), &message), Some(reply));
        Ok(reply)
    }
}

/// The computer's side. Returns the last reply, and how many sectors it had to send.
fn send(device: &mut Device, image: &ImageRecord, body: &[u8]) -> Result<(Reply, usize), Gone> {
    let mut sent = 0;
    let mut last = device.ask(Request::Begin(*image))?;
    if last != Reply::Good {
        return Ok((last, sent));
    }
    for (i, sector) in body.chunks(SECTOR).enumerate() {
        let offset = (i * SECTOR) as u32;
        let crc = crc32(sector);
        match device.ask(Request::Compare { offset, crc })? {
            Reply::Good => continue,
            Reply::Differs => sent += 1,
            other => return Ok((other, sent)),
        }
        for (i, data) in sector.chunks(PART).enumerate() {
            let offset = offset + (i * PART) as u32;
            last = device.ask(Request::Part { offset, data })?;
            if last != Reply::Good {
                return Ok((last, sent));
            }
        }
    }
    Ok((device.ask(Request::Finish)?, sent))
}

fn version_that_starts(f: &mut Sim, layout: &Layout) -> Option<u16> {
    match next(choose(f, layout)) {
        Next::Start(choice) => Some(choice.image.version[1]),
        Next::Recover => None,
        Next::Retry(e) => panic!("{e:?}"),
    }
}

#[test]
fn it_begins_only_when_every_slot_was_read_and_none_can_start() {
    for layout in [ONE, TWO] {
        assert_eq!(next(choose(&mut Sim::new(FLASH), &layout)), Next::Recover);
        assert_eq!(next(choose(&mut damaged(&layout), &layout)), Next::Recover);
        for &slot in layout.slots() {
            let mut f = damaged(&layout);
            write(&mut f, &layout, slot, 2);
            assert_eq!(version_that_starts(&mut f, &layout), Some(2));
        }
    }
    // A trial that failed is no reason for recovery either, as long as its program is whole.
    let mut f = damaged(&TWO);
    f.data[0x1000..0x3000].fill(0xFF);
    write(&mut f, &TWO, Slot::B, 2);
    select(&mut f, &TWO, Slot::B).unwrap();
    for _ in 0..5 {
        assert_eq!(version_that_starts(&mut f, &TWO), Some(2));
    }
    // What could not be read may be good.
    struct Broken;
    impl Flash for Broken {
        type Error = PowerCut;
        fn read(&mut self, _: u32, _: &mut [u8]) -> Result<(), PowerCut> {
            Err(PowerCut)
        }
        fn program(&mut self, _: u32, _: &[u8]) -> Result<(), PowerCut> {
            panic!("it writes")
        }
        fn erase_sector(&mut self, _: u32) -> Result<(), PowerCut> {
            panic!("it erases")
        }
    }
    for layout in [ONE, TWO] {
        let retry = Next::Retry(Error::Flash(PowerCut));
        assert_eq!(next(choose(&mut Broken, &layout)), retry);
    }
}

#[test]
fn a_new_program_starts_and_nothing_else_has_changed() {
    for layout in [ONE, TWO] {
        for repeat in [false, true] {
            let mut f = damaged(&layout);
            let before = f.data.clone();
            let mut device = Device::new(&mut f, &layout);
            device.repeat = repeat;
            let hello = device.ask(Request::Hello);
            assert_eq!(
                hello,
                Ok(Reply::Waiting {
                    bootloader: 1,
                    target: TARGET,
                    max_image: 0x2000
                })
            );
            assert_eq!(
                send(&mut device, &record(2), &body(2)),
                Ok((Reply::Starts, 2))
            );
            let slot = layout.slot_region(Slot::A);
            let (start, end) = (slot.start as usize, slot.end as usize);
            assert_eq!(f.data[..start], before[..start]);
            assert_eq!(f.data[end..], before[end..]);
            assert_eq!(version_that_starts(&mut f, &layout), Some(2));
        }
    }
}

/// The slot choice stays as it was. Whatever it says, the new program starts, every time.
#[test]
fn the_new_program_starts_after_any_slot_choice() {
    for (newest, older) in [(Slot::A, Slot::B), (Slot::B, Slot::A)] {
        for state in 0..8u8 {
            for older_state in 0..8u8 {
                let mut f = damaged(&TWO);
                for (at, sequence, slot, state) in
                    [(0x1000, 4, older, older_state), (0x2000, 5, newest, state)]
                {
                    let selection = Selection {
                        tried: state & 1 != 0,
                        confirmed: state & 2 != 0,
                        rejected: state & 4 != 0,
                        ..Selection::new(sequence, slot)
                    };
                    f.data[at..at + SECTOR].fill(0xFF);
                    f.data[at..at + SELECTION_RECORD_LEN].copy_from_slice(&selection.to_bytes());
                }
                assert_eq!(version_that_starts(&mut f, &TWO), None);
                let mut device = Device::new(&mut f, &TWO);
                let (reply, _) = send(&mut device, &record(2), &body(2)).unwrap();
                assert_eq!(reply, Reply::Starts);
                for _ in 0..4 {
                    assert_eq!(version_that_starts(&mut f, &TWO), Some(2));
                }
            }
        }
    }
}

/// The bootloader has to begin to listen before its watchdog restarts the device.
#[test]
fn no_slot_is_read_twice_before_it_begins() {
    struct Counts(Sim, usize);
    impl Flash for Counts {
        type Error = PowerCut;
        fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), PowerCut> {
            self.1 += buf.len();
            self.0.read(offset, buf)
        }
        fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), PowerCut> {
            self.0.program(offset, data)
        }
        fn erase_sector(&mut self, offset: u32) -> Result<(), PowerCut> {
            self.0.erase_sector(offset)
        }
    }
    let records = 2 * (IMAGE_RECORD_LEN + SELECTION_RECORD_LEN);
    for (first, second) in [
        (Slot::A, Slot::B),
        (Slot::B, Slot::A),
        (Slot::A, Slot::A),
        (Slot::B, Slot::B),
    ] {
        for (tried, confirmed) in [(false, false), (true, false), (true, true)] {
            let mut f = damaged(&TWO);
            for (at, sequence, slot) in [(0x1000, 4, first), (0x2000, 5, second)] {
                let selection = Selection {
                    tried,
                    confirmed,
                    ..Selection::new(sequence, slot)
                };
                f.data[at..at + SELECTION_RECORD_LEN].copy_from_slice(&selection.to_bytes());
            }
            let mut f = Counts(f, 0);
            assert_eq!(next(choose(&mut f, &TWO)), Next::Recover);
            assert_eq!(f.1, records + 2 * LENGTH as usize, "{first:?} {second:?}");
        }
    }
}

/// An erase that fails must not pass as done, even if the bytes behind it can be written.
#[test]
fn a_failed_erase_is_reported() {
    struct Stuck(Sim, u32);
    impl Flash for Stuck {
        type Error = PowerCut;
        fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), PowerCut> {
            self.0.read(offset, buf)
        }
        fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), PowerCut> {
            self.0.program(offset, data)
        }
        fn erase_sector(&mut self, offset: u32) -> Result<(), PowerCut> {
            if offset == self.1 {
                return Err(PowerCut);
            }
            self.0.erase_sector(offset)
        }
    }
    let refused = Reply::Refused(Reason::Flash);
    let answer = |stuck: u32, requests: &[Request]| {
        let mut f = Stuck(damaged(&TWO), stuck);
        // Already empty, so that a write alone would work.
        f.0.data[stuck as usize..stuck as usize + SECTOR].fill(0xFF);
        let mut recovery = Recovery::new(&TWO, 1);
        let replies = requests.iter().map(|request| {
            let message = bytes(|put| request.write(put));
            recovery.answer(&mut f, request.kind(), &message).unwrap()
        });
        replies.collect::<Vec<_>>()
    };
    let begin = Request::Begin(record(2));
    let part = Request::Part {
        offset: 0,
        data: &[0; PART],
    };
    assert_eq!(answer(TWO.image_record(Slot::A), &[begin]), [refused]);
    assert_eq!(answer(TWO.slot_a, &[begin, part]), [Reply::Good, refused]);
}

#[test]
fn the_power_goes_at_every_write_and_erase() {
    for layout in [ONE, TWO] {
        let mut whole = damaged(&layout);
        send(&mut Device::new(&mut whole, &layout), &record(2), &body(2)).unwrap();
        let operations = whole.log.len();
        assert!(operations > 8);
        for first in 0..operations {
            for damage in DAMAGE {
                let mut f = damaged(&layout);
                f.left = Some((first, damage));
                let ended = send(&mut Device::new(&mut f, &layout), &record(2), &body(2));
                assert_eq!(ended, Err(Gone), "{first} {damage:?}");
                // The power goes once more while it goes on, and then not again.
                for second in [Some(first % 5), None] {
                    f.left = second.map(|n| (n, damage));
                    // Only the whole program ever starts.
                    match version_that_starts(&mut f, &layout) {
                        None => {
                            let mut device = Device::new(&mut f, &layout);
                            let ended = send(&mut device, &record(2), &body(2));
                            assert!(second.is_some() || ended.unwrap().0 == Reply::Starts);
                        }
                        version => assert_eq!(version, Some(2)),
                    }
                }
                assert_eq!(version_that_starts(&mut f, &layout), Some(2));
            }
        }
    }
}

#[test]
fn after_the_cable_was_gone_only_the_rest_is_sent() {
    for left in 0.. {
        let mut f = damaged(&TWO);
        let mut device = Device::new(&mut f, &TWO);
        device.left = left;
        if send(&mut device, &record(2), &body(2)).is_ok() {
            // Begin, two sectors with five parts, and Finish.
            assert_eq!(left, 1 + 2 + 5 + 1);
            break;
        }
        assert_eq!(version_that_starts(&mut f, &TWO), None, "{left}");
        // The device has restarted, so it knows nothing any more.
        let mut device = Device::new(&mut f, &TWO);
        assert_eq!(
            device.ask(Request::Finish),
            Ok(Reply::Refused(Reason::NotBegun))
        );
        let (reply, sent) = send(&mut device, &record(2), &body(2)).unwrap();
        let there = [1 + 1 + 4, 1 + 1 + 4 + 1 + 1]
            .iter()
            .filter(|n| **n <= left);
        assert_eq!((reply, sent), (Reply::Starts, 2 - there.count()), "{left}");
        assert_eq!(version_that_starts(&mut f, &TWO), Some(2));
    }
}

#[test]
fn a_flipped_bit_is_repaired_with_one_sector() {
    let mut f = damaged(&TWO);
    let mut device = Device::new(&mut f, &TWO);
    let ended = send(&mut device, &record(1), &body(1));
    assert_eq!(ended, Ok((Reply::Starts, 1)));
    assert_eq!(version_that_starts(&mut f, &TWO), Some(1));
}

#[test]
fn a_wrong_image_never_starts() {
    let mut f = damaged(&TWO);
    let mut device = Device::new(&mut f, &TWO);
    let wrong = Reply::Refused(Reason::WrongImage);
    let mut other = body(2);
    other[4999] ^= 1;
    assert_eq!(send(&mut device, &record(2), &other), Ok((wrong, 2)));
    assert_eq!(version_that_starts(device.flash, &TWO), None);
    // The same device takes the right one after that, and only the wrong sector.
    let ended = send(&mut device, &record(2), &body(2));
    assert_eq!(ended, Ok((Reply::Starts, 1)));
    assert_eq!(version_that_starts(&mut f, &TWO), Some(2));
}

#[test]
fn what_does_not_fit_is_refused_before_anything_is_erased() {
    let mut f = damaged(&TWO);
    let mut device = Device::new(&mut f, &TWO);
    let good = record(2);
    let begin = |change: fn(&mut ImageRecord)| {
        let mut image = good;
        change(&mut image);
        Request::Begin(image)
    };
    let data = &[0; PART + 4][..];
    for (request, reason) in [
        (begin(|i| i.target = 8), Reason::Target),
        (begin(|i| i.length = 0x2004), Reason::TooLarge),
        (begin(|i| i.length = u32::MAX), Reason::TooLarge),
        (begin(|i| i.length = 0), Reason::Record),
        (begin(|i| i.length = 4998), Reason::Record),
        (Request::Compare { offset: 0, crc: 0 }, Reason::NotBegun),
        (
            Request::Part {
                offset: 0,
                data: &data[..4],
            },
            Reason::NotBegun,
        ),
        (Request::Finish, Reason::NotBegun),
    ] {
        assert_eq!(
            device.ask(request),
            Ok(Reply::Refused(reason)),
            "{request:?}"
        );
    }
    let mut bytes = good.to_bytes();
    bytes[30] ^= 1;
    let reply = device.recovery.answer(device.flash, 34, &bytes);
    assert_eq!(reply, Some(Reply::Refused(Reason::Record)));
    assert!(device.flash.log.is_empty());

    assert_eq!(device.ask(Request::Begin(good)), Ok(Reply::Good));
    device.flash.log.clear();
    for (offset, length) in [
        (0, 0),
        (0, 3),
        (2, 4),
        (0, PART + 4),
        (4092, 8),
        // The image ends at 5000.
        (4996, 8),
        (5000, 4),
        (0x2000, 4),
        (u32::MAX - 3, 4),
    ] {
        let data = &data[..length];
        let reply = device.ask(Request::Part { offset, data });
        assert_eq!(reply, Ok(Reply::Refused(Reason::Part)), "{offset} {length}");
    }
    for offset in [4, 0x2000, u32::MAX - 4095] {
        let reply = device.ask(Request::Compare { offset, crc: 0 });
        assert_eq!(reply, Ok(Reply::Refused(Reason::Part)), "{offset}");
    }
    // A program that ends with a sector. Nothing begins behind it.
    let mut whole = good;
    whole.length = SECTOR as u32;
    assert_eq!(device.ask(Request::Begin(whole)), Ok(Reply::Good));
    device.flash.log.clear();
    let (offset, crc) = (SECTOR as u32, 0);
    let behind = device.ask(Request::Compare { offset, crc });
    assert_eq!(behind, Ok(Reply::Refused(Reason::Part)));
    let data = &data[..4];
    let behind = device.ask(Request::Part { offset, data });
    assert_eq!(behind, Ok(Reply::Refused(Reason::Part)));
    assert!(device.flash.log.is_empty());
}

#[test]
fn other_messages_get_no_reply() {
    let mut f = damaged(&TWO);
    let mut recovery = Recovery::new(&TWO, 1);
    for kind in 0..=255 {
        for length in [0, 1, 3, 4, 7, 8, 9, 59, 60, 61, MAX_REQUEST] {
            let known = matches!(
                (kind, length),
                (33 | 37, 0) | (34, 60) | (35, 8) | (36, 4..)
            );
            let reply = recovery.answer(&mut f, kind, &vec![0x5A; length]);
            assert_eq!(reply.is_some(), known, "{kind} {length}");
        }
        assert_eq!(Reply::read(kind, &[9; 5]), None);
    }
    assert!(f.log.is_empty());
    let longest = Request::Part {
        offset: 0,
        data: &[0; PART],
    };
    assert_eq!(bytes(|put| longest.write(put)).len(), MAX_REQUEST);
}

/// Flash that does not keep a bit.
#[test]
fn worn_out_flash_is_reported() {
    struct Worn(Sim);
    impl Flash for Worn {
        type Error = PowerCut;
        fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), PowerCut> {
            self.0.read(offset, buf)
        }
        fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), PowerCut> {
            self.0.program(offset, data)?;
            self.0.data[0x4010] |= 1;
            Ok(())
        }
        fn erase_sector(&mut self, offset: u32) -> Result<(), PowerCut> {
            self.0.erase_sector(offset)
        }
    }
    let mut f = Worn(damaged(&TWO));
    let mut recovery = Recovery::new(&TWO, 1);
    let mut ask = |request: Request| {
        let message = bytes(|put| request.write(put));
        recovery.answer(&mut f, request.kind(), &message).unwrap()
    };
    assert_eq!(ask(Request::Begin(record(2))), Reply::Good);
    let data = &[0; PART];
    let refused = Reply::Refused(Reason::Flash);
    assert_eq!(
        ask(Request::Part {
            offset: 0x1000,
            data: &data[..904]
        }),
        refused
    );
    assert_eq!(ask(Request::Part { offset: 0, data }), Reply::Good);
    assert_eq!(f.0.log[1], Op::Erase(0x4000));
}
