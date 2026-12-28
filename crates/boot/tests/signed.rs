//! Signed start in simulated flash: only programs that are signed with the key of the bootloader
//! start. The signature here is a stand-in, which says who signed what. The real one is checked in
//! the emulator, by scripts/signed_start_test.sh.

mod sim;

use auris_boot::{
    recovery::{Next, PART, Reason, Recovery, Reply, Request, next},
    *,
};
use sha2::{Digest, Sha256};
use sim::{DAMAGE, PowerCut, SECTOR, Sim};

const LAYOUT: Layout = Layout {
    slot_a: 0x3000,
    slot_b: Some(SlotB {
        start: 0x6000,
        selection: [0x1000, 0x2000],
    }),
    slot_size: 0x3000,
    sector_size: SECTOR as u32,
    target: 7,
};
const LENGTH: usize = 5000;
const KEY: [u8; 32] = [0xA1; 32];
const OTHER_KEY: [u8; 32] = [0xB2; 32];

struct Device {
    flash: Sim,
    key: Option<Key>,
}

struct Key {
    key: [u8; 32],
    refused: Vec<u32>,
}

impl StartKey for Key {
    fn signed(&mut self, hash: &[u8; 32], signature: &Signature) -> bool {
        signature.0[..32] == self.key && signature.0[32..64] == *hash
    }
    fn refused(&mut self, offset: u32) {
        self.refused.push(offset);
    }
}

impl Flash for Device {
    type Error = PowerCut;
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), PowerCut> {
        self.flash.read(offset, buf)
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), PowerCut> {
        self.flash.program(offset, data)
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), PowerCut> {
        self.flash.erase_sector(offset)
    }
    fn start_key(&mut self) -> Option<&mut dyn StartKey> {
        self.key.as_mut().map(|key| key as &mut dyn StartKey)
    }
}

impl Device {
    fn new(key: Option<[u8; 32]>) -> Self {
        let refused = Vec::new();
        Self {
            flash: Sim::new(0x9000),
            key: key.map(|key| Key { key, refused }),
        }
    }

    /// Writes the image as an update or a cable does, with a record that fits it.
    fn write(&mut self, slot: Slot, version: u16, image: &[u8]) {
        let region = LAYOUT.slot_region(slot);
        self.flash.data[region.start as usize..region.end as usize].fill(0xFF);
        let at = region.start as usize;
        self.flash.data[at..at + image.len()].copy_from_slice(image);
        let at = LAYOUT.image_record(slot) as usize;
        let record = record(version, image).to_bytes();
        self.flash.data[at..at + record.len()].copy_from_slice(&record);
    }

    /// The version that starts, or None for recovery.
    fn reset(&mut self) -> Option<u16> {
        match next(choose(self, &LAYOUT)) {
            Next::Start(choice) => Some(choice.image.version[1]),
            Next::Recover => None,
            Next::Retry(e) => panic!("{e:?}"),
        }
    }

    fn refused(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.key.as_mut().unwrap().refused)
    }
}

fn program(version: u16) -> Vec<u8> {
    (0..LENGTH)
        .map(|i| ((i * 31) >> 3) as u8 ^ version as u8)
        .collect()
}

fn record(version: u16, image: &[u8]) -> ImageRecord {
    ImageRecord {
        target: LAYOUT.target,
        length: image.len() as u32,
        version: [0, version, 0],
        sha256: Sha256::digest(image).into(),
    }
}

/// A signed image whose signature is about `about`, which can be another program.
fn sign(program: &[u8], about: &ImageRecord, key: [u8; 32]) -> Vec<u8> {
    let statement = statement(about);
    let mut signature = [0; SIGNATURE_LEN];
    signature[..32].copy_from_slice(&key);
    signature[32..64].copy_from_slice(&Sha256::digest(statement));
    [program, &statement, &signature].concat()
}

fn signed(version: u16, key: [u8; 32]) -> Vec<u8> {
    let program = program(version);
    let about = record(version, &program);
    sign(&program, &about, key)
}

/// Images that must not start, each with a record in flash that fits it.
fn bad(version: u16) -> Vec<(&'static str, Vec<u8>)> {
    let own = program(version);
    let about = record(version, &own);
    let good = sign(&own, &about, KEY);
    let flip = |at: usize| {
        let mut image = good.clone();
        image[at] ^= 1;
        image
    };
    let another = |about| sign(&own, &about, KEY);
    vec![
        ("unsigned", own.clone()),
        ("shorter than a signature", own[..SIGNED_BY - 4].to_vec()),
        ("as long as a signature", good[LENGTH..].to_vec()),
        ("another key", signed(version, OTHER_KEY)),
        ("a changed program", flip(100)),
        ("a changed statement", flip(LENGTH + 4)),
        ("a change behind the record", flip(LENGTH + 62)),
        ("a changed signature", flip(LENGTH + STATEMENT_LEN)),
        (
            "the signature of another program",
            another(record(version, &program(9))),
        ),
        (
            "the signature of another version",
            another(ImageRecord {
                version: [0, 9, 0],
                ..about
            }),
        ),
        (
            "the signature for another target",
            another(ImageRecord { target: 8, ..about }),
        ),
        (
            "the signature of a shorter program",
            another(record(version, &own[..LENGTH - 4])),
        ),
        ("more behind the signature", [&good[..], &[0; 4]].concat()),
        (
            "signed twice, the last time by somebody else",
            sign(&good, &record(version, &good), OTHER_KEY),
        ),
    ]
}

#[test]
fn without_a_key_everything_whole_starts() {
    let mut device = Device::new(None);
    for image in [program(1), signed(1, KEY), signed(1, OTHER_KEY)] {
        device.write(Slot::A, 1, &image);
        assert_eq!(device.reset(), Some(1));
    }
}

#[test]
fn only_a_program_with_the_right_signature_starts() {
    let slots = [Slot::A, Slot::B];
    for slot in slots {
        let mut device = Device::new(Some(KEY));
        device.write(slot, 1, &signed(1, KEY));
        assert_eq!((device.reset(), device.refused()), (Some(1), vec![]));
        for (what, image) in bad(1) {
            device.write(slot, 1, &image);
            assert_eq!(device.reset(), None, "{what} in {slot:?}");
            assert_eq!(device.refused(), [LAYOUT.slot(slot)], "{what}");
            // The bootloader without a key starts all of them.
            let mut off = Device::new(None);
            off.flash = device.flash.clone();
            assert_eq!(off.reset(), Some(1), "{what}");
        }
    }
}

#[test]
fn a_refused_update_leaves_the_old_program_running() {
    for (what, image) in bad(2) {
        let mut device = Device::new(Some(KEY));
        device.write(Slot::A, 1, &signed(1, KEY));
        assert_eq!(device.reset(), Some(1));
        keep(&mut device, &LAYOUT, Slot::A).unwrap();
        device.write(Slot::B, 2, &image);
        // `select` runs in the program, which has no key. It cannot let anything start.
        let mut running = Device::new(None);
        running.flash = device.flash.clone();
        select(&mut running, &LAYOUT, Slot::B).unwrap();
        device.flash = running.flash;
        for _ in 0..3 {
            assert_eq!(device.reset(), Some(1), "{what}");
        }
    }
}

#[test]
fn a_signed_update_has_its_trial_and_its_way_back() {
    for confirms in [true, false] {
        let mut device = Device::new(Some(KEY));
        device.write(Slot::A, 1, &signed(1, KEY));
        keep(&mut device, &LAYOUT, Slot::A).unwrap();
        device.write(Slot::B, 2, &signed(2, KEY));
        select(&mut device, &LAYOUT, Slot::B).unwrap();
        assert_eq!(device.reset(), Some(2));
        if confirms {
            confirm(&mut device, &LAYOUT, Slot::B).unwrap();
        }
        let after = if confirms { 2 } else { 1 };
        assert_eq!(device.reset(), Some(after));
        assert_eq!(device.refused(), []);
    }
}

#[test]
fn turning_it_on_refuses_what_is_not_signed_and_off_starts_it_again() {
    let mut device = Device::new(None);
    device.write(Slot::A, 1, &program(1));
    assert_eq!(device.reset(), Some(1));
    device.key = Device::new(Some(KEY)).key;
    assert_eq!(device.reset(), None);
    device.key = None;
    assert_eq!(device.reset(), Some(1));
}

/// Sends an image to a bootloader in recovery and returns its last reply.
fn recover(device: &mut Device, version: u16, image: &[u8]) -> Reply {
    let mut recovery = Recovery::new(&LAYOUT, 1);
    let mut ask = |request: Request| {
        let mut message = Vec::new();
        request.write(&mut |part| message.extend_from_slice(part));
        recovery.answer(device, request.kind(), &message).unwrap()
    };
    assert_eq!(ask(Request::Begin(record(version, image))), Reply::Good);
    for (i, sector) in image.chunks(SECTOR).enumerate() {
        for (j, data) in sector.chunks(PART).enumerate() {
            let offset = (i * SECTOR + j * PART) as u32;
            assert_eq!(ask(Request::Part { offset, data }), Reply::Good);
        }
    }
    ask(Request::Finish)
}

#[test]
fn recovery_takes_only_a_signed_program() {
    for (what, image) in bad(3) {
        let mut device = Device::new(Some(KEY));
        let expected = match what {
            // The signature is good, but this is not the program that was signed.
            "a changed program" | "the signature of another program" => Reason::WrongImage,
            _ => Reason::NotSigned,
        };
        assert_eq!(
            recover(&mut device, 3, &image),
            Reply::Refused(expected),
            "{what}"
        );
        assert_eq!(device.reset(), None, "{what}");
        // The same device takes a good one afterwards.
        assert_eq!(recover(&mut device, 4, &signed(4, KEY)), Reply::Starts);
        assert_eq!(device.reset(), Some(4));
    }
    let mut off = Device::new(None);
    assert_eq!(recover(&mut off, 3, &program(3)), Reply::Starts);
}

/// A power cut during the writes of the slot choice never lets an unsigned program start.
#[test]
fn no_power_cut_starts_an_unsigned_program() {
    for damage in DAMAGE {
        for cut in 0..6 {
            let mut device = Device::new(Some(KEY));
            device.write(Slot::A, 1, &signed(1, KEY));
            keep(&mut device, &LAYOUT, Slot::A).unwrap();
            device.write(Slot::B, 2, &program(2));
            device.flash.left = Some((cut, damage));
            let _ = select(&mut device, &LAYOUT, Slot::B);
            device.flash.left = None;
            assert_eq!(device.reset(), Some(1), "{cut} {damage:?}");
        }
    }
}
