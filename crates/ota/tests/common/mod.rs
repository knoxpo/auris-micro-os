//! A device with simulated flash, and signed releases for it.

#![allow(dead_code, unused_imports, reason = "each test file uses a part of it")]

#[path = "../../../boot/tests/sim/mod.rs"]
pub mod sim;

use auris_boot::{
    Choice, Error as BootError, Flash, ImageRecord, Layout, Reason, Region, RegionError, Slot,
};
use auris_ota::{Boards, Device, Error, MAX_MANIFEST, Manifest, Signature, Update, Verifier};
use std::sync::OnceLock;

use sha2::{Digest, Sha256};
pub use sim::{DAMAGE, Damage, Op, PowerCut, SECTOR, Sim};

/// As on the ESP32, with smaller slots.
pub const LAYOUT: Layout = Layout {
    selection: [0x1_0000, 0x1_1000],
    slots: [0x2_0000, 0x5_0000],
    slot_size: 0x3_0000,
    sector_size: SECTOR as u32,
    target: 7,
};
pub const PROGRESS: Region = Region::new(0x1_7000, 0x1_9000);
const END: usize = 0x8_0000;
/// Two saves on the way and one at the end, which is in the middle of a sector.
pub const SIZE: u32 = 2 * 0x1_0000 + 5000;

/// Stands in for a real signature check. It protects nothing, so it is only here.
pub struct FakeVerifier;

impl Verifier for FakeVerifier {
    fn verify(&self, key: u32, message: &[u8], signature: &Signature) -> bool {
        key == 5 && *signature == fake_signature(message)
    }
}

pub fn fake_signature(message: &[u8]) -> Signature {
    let mut signature = [0; 64];
    signature[..32].copy_from_slice(&Sha256::digest(message));
    signature
}

pub fn device(running: Slot) -> Device<'static, FakeVerifier> {
    Device {
        layout: LAYOUT,
        progress: PROGRESS,
        running,
        product: "lamp",
        board_revision: 3,
        epoch: 2,
        bootloader: 4,
        flash_layout: 1,
        verifier: FakeVerifier,
    }
}

/// The same images are needed thousands of times.
pub fn image(version: u16) -> &'static [u8] {
    static IMAGES: [OnceLock<Vec<u8>>; 32] = [const { OnceLock::new() }; 32];
    IMAGES[usize::from(version)].get_or_init(|| {
        (0..SIZE)
            .map(|i| (i.wrapping_mul(31) ^ (i >> 8)) as u8 ^ version as u8)
            .collect()
    })
}

pub fn manifest(version: u16) -> Manifest<'static> {
    Manifest {
        product: "lamp",
        boards: Boards::new(&[2, 3]).unwrap(),
        target: 7,
        size: SIZE,
        sha256: Sha256::digest(image(version)).into(),
        version: [0, version, 0],
        epoch: 2,
        oldest_bootloader: 4,
        settings: 1,
        flash_layout: 1,
        release: version.into(),
        build: "0123abcd",
        key: 5,
    }
}

pub fn encode(manifest: &Manifest) -> Vec<u8> {
    manifest.encode(&mut [0; MAX_MANIFEST]).unwrap().to_vec()
}

/// A release as it arrives: what was signed, the signature and the image.
#[derive(Clone)]
pub struct Release {
    pub manifest: Vec<u8>,
    pub signature: Signature,
    pub image: Vec<u8>,
}

pub fn release(version: u16) -> Release {
    let manifest = encode(&manifest(version));
    Release {
        signature: fake_signature(&manifest),
        manifest,
        image: image(version).to_vec(),
    }
}

/// Flash with version 1 in slot A as a cable leaves it: nothing is selected.
pub fn from_cable() -> Sim {
    let mut f = Sim::new(END);
    // What an update must not touch: factory data and what follows the slots.
    f.data[0x1_2000..0x1_7000].fill(0x5A);
    f.data[..0x1_0000].fill(0xA5);
    put(&mut f, Slot::A, 1);
    f
}

pub fn put(f: &mut Sim, slot: Slot, version: u16) {
    let image = image(version);
    let at = LAYOUT.slot(slot) as usize;
    f.data[at..at + LAYOUT.slot_size as usize].fill(0xFF);
    f.data[at..at + image.len()].copy_from_slice(image);
    let record = ImageRecord {
        target: 7,
        length: SIZE,
        version: [0, version, 0],
        sha256: Sha256::digest(image).into(),
    };
    let at = LAYOUT.image_record(slot) as usize;
    f.data[at..at + 60].copy_from_slice(&record.to_bytes());
}

/// What can go wrong with the flash that `Device::limit` gives. The device uses only that one, so
/// these tests also show that it allows all that an update needs.
pub type Failure = Error<RegionError<PowerCut>>;

pub fn begin(f: &mut Sim, running: Slot, r: &Release) -> Result<Update, Failure> {
    let device = device(running);
    device.begin(
        &mut device.limit(f, || ()),
        &r.manifest,
        &r.signature,
        |_| Ok(()),
    )
}

/// Sends the rest of the image, a sector at a time.
pub fn send<F: Flash>(f: &mut F, update: &mut Update, r: &Release) -> Result<(), Error<F::Error>> {
    while update.written() < r.image.len() as u32 {
        let at = update.written();
        let end = (at as usize + SECTOR).min(r.image.len());
        update.write(f, at, &r.image[at as usize..end])?;
    }
    Ok(())
}

pub fn install(f: &mut Sim, running: Slot, r: &Release) -> Result<(), Failure> {
    let mut update = begin(f, running, r)?;
    let mut f = device(running).limit(f, || ());
    send(&mut f, &mut update, r)?;
    update.finish(&mut f)
}

/// An update up to its confirmation, with the restart in between.
pub fn install_and_confirm(f: &mut Sim, running: Slot, r: &Release) -> Result<(), Failure> {
    install(f, running, r)?;
    // The bootloader is not limited.
    let Ok(choice) = auris_boot::choose(f, &LAYOUT) else {
        return Err(Error::Boot(BootError::Flash(RegionError::Flash(PowerCut))));
    };
    assert_eq!(
        (choice.slot, choice.reason),
        (running.other(), Reason::Trial)
    );
    let mut f = device(choice.slot).limit(f, || ());
    Ok(auris_boot::confirm(&mut f, &LAYOUT, choice.slot)?)
}

/// A reset. Whatever starts has to be a whole image.
pub fn boot(f: &mut Sim) -> (u16, Choice) {
    let choice = auris_boot::choose(f, &LAYOUT).expect("must always find something to start");
    let at = LAYOUT.slot(choice.slot) as usize;
    let version = choice.image.version[1];
    assert!(f.data[at..].starts_with(image(version)));
    (version, choice)
}

pub fn read<const N: usize>(f: &mut Sim, at: u32) -> [u8; N] {
    let mut bytes = [0; N];
    f.read(at, &mut bytes).unwrap();
    bytes
}

pub const ON_TRIAL: Failure = Error::Boot(BootError::NotConfirmed);
