//! Whole updates of a device with signed start on, with a power cut at every write and erase. The
//! signature for the start is a stand-in, as in crates/boot/tests/signed.rs.

mod common;

use auris_boot::{
    Flash, ImageRecord, Reason, SIGNATURE_LEN, SIGNED_BY, Signature, Slot, StartKey, choose,
    confirm, statement,
};
use auris_ota::Manifest;
use common::*;
use sha2::{Digest, Sha256};

const KEY: [u8; 32] = [0xA1; 32];

/// The same flash as the bootloader sees it. The program that runs has no key.
struct Bootloader<'a>(&'a mut Sim, Key);
struct Key;

impl StartKey for Key {
    fn signed(&mut self, hash: &[u8; 32], signature: &Signature) -> bool {
        signature.0[..32] == KEY && signature.0[32..64] == *hash
    }
}

impl Flash for Bootloader<'_> {
    type Error = PowerCut;
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), PowerCut> {
        self.0.read(offset, buf)
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), PowerCut> {
        self.0.program(offset, data)
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), PowerCut> {
        self.0.erase_sector(offset)
    }
    fn start_key(&mut self) -> Option<&mut dyn StartKey> {
        Some(&mut self.1)
    }
}

fn record(version: u16, image: &[u8]) -> ImageRecord {
    ImageRecord {
        target: LAYOUT.target,
        length: image.len() as u32,
        version: [0, version, 0],
        sha256: Sha256::digest(image).into(),
    }
}

/// As long as the images of the other tests.
fn signed(version: u16) -> Vec<u8> {
    let program = &image(version)[..SIZE as usize - SIGNED_BY];
    let statement = statement(&record(version, program));
    let mut signature = [0; SIGNATURE_LEN];
    signature[..32].copy_from_slice(&KEY);
    signature[32..64].copy_from_slice(&Sha256::digest(statement));
    [program, &statement, &signature].concat()
}

/// A release that the program accepts. Only the bootloader looks at the signature in the image.
fn release_of(version: u16, image: Vec<u8>) -> Release {
    let manifest = encode(&Manifest {
        sha256: Sha256::digest(&image).into(),
        ..manifest(version)
    });
    Release {
        signature: fake_signature(&manifest),
        manifest,
        image,
    }
}

/// Version 1 in slot A, signed, as a cable leaves it.
fn device_with_1() -> Sim {
    let mut f = from_cable();
    let image = signed(1);
    let at = LAYOUT.slot(Slot::A) as usize;
    f.data[at..at + image.len()].copy_from_slice(&image);
    let at = LAYOUT.image_record(Slot::A) as usize;
    f.data[at..at + 60].copy_from_slice(&record(1, &image).to_bytes());
    f
}

/// A reset, and which version starts. Whatever starts has to be a whole signed image.
fn reset(f: &mut Sim) -> Result<(u16, Reason), PowerCut> {
    let choice = match choose(&mut Bootloader(f, Key), &LAYOUT) {
        Ok(choice) => choice,
        Err(auris_boot::Error::Flash(e)) => return Err(e),
        Err(e) => panic!("must always find something to start: {e:?}"),
    };
    let at = LAYOUT.slot(choice.slot) as usize;
    let version = choice.image.version[1];
    assert!(f.data[at..].starts_with(&signed(version)), "{version}");
    Ok((version, choice.reason))
}

/// The update, the restart, and the confirmation if the new version starts. None if the power went.
fn update(f: &mut Sim, r: &Release) -> Option<u16> {
    install(f, Slot::A, r).ok()?;
    let (version, reason) = reset(f).ok()?;
    if reason == Reason::Trial {
        confirm(f, &LAYOUT, Slot::B).ok()?;
    }
    Some(version)
}

/// Cuts the power at every write and erase of this update. `after` is the version that it ends with.
fn cut_everywhere(r: &Release, after: u16) {
    let start = device_with_1();
    let mut whole = start.clone();
    assert_eq!(update(&mut whole, r), Some(after));
    let log = whole.log;
    let choice = |op: &Op| {
        let (Op::Erase(at) | Op::Program(at)) = *op;
        (CHOICE.start..CHOICE.end).contains(&at)
    };
    // The running slot was confirmed first. The second erase there belongs to the selection.
    let erases = log.iter().enumerate();
    let mut erases = erases.filter(|(_, op)| matches!(op, Op::Erase(_)) && choice(op));
    let selected = erases.nth(1).expect("it selects slot B").0 + 1;
    assert!(log.len() > 70 && selected < log.len());

    for at in 0..log.len() {
        for damage in DAMAGE {
            let told = format!("{:?} {damage:?}", log[at]);
            let mut f = start.clone();
            f.left = Some((at, damage));
            assert_eq!(update(&mut f, r), None, "{told}");
            assert_eq!(f.log, log[..=at], "the power did not go there: {told}");
            f.left = None;

            // Nothing confirms, so it has to settle.
            let mut g = f.clone();
            for _ in 0..3 {
                let (version, _) = reset(&mut g).unwrap();
                assert!(version == 1 || (after == 2 && at >= selected), "{told}");
            }
            assert_eq!(reset(&mut g), reset(&mut g), "{told}");

            // The same update again, unless the new version runs already.
            if reset(&mut f).unwrap().0 == 1 {
                assert_eq!(update(&mut f, r), Some(after), "{told}");
                assert_eq!(reset(&mut f).unwrap().0, after, "{told}");
            }
        }
    }
}

#[test]
fn a_signed_update_survives_every_cut() {
    cut_everywhere(&release_of(2, signed(2)), 2);
}

#[test]
fn no_cut_starts_an_unsigned_update() {
    cut_everywhere(&release_of(2, image(2).to_vec()), 1);
}
