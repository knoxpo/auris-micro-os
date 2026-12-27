//! Whole updates with the real signature check, on the limited flash.

mod common;

use auris_boot::{Error as BootError, Flash, RangeError, Reason, Region, RegionError, Slot};
use auris_ota::{Device, Error, Keys, Manifest, PUBLIC_KEY_LEN, Refusal, Signature, Verifier};
use common::*;
use p256::ecdsa::{Signature as Signed, SigningKey, signature::Signer};

/// Private keys of these tests alone. No product may use a key that anybody can read.
const TEST_KEY: [u8; 32] = [0x11; 32];
const OTHER_TEST_KEY: [u8; 32] = [0x22; 32];

fn public(private: &[u8; 32]) -> [u8; PUBLIC_KEY_LEN] {
    let key = SigningKey::from_slice(private).unwrap();
    let point = key.verifying_key().to_encoded_point(false);
    point.as_bytes().try_into().unwrap()
}

fn sign(private: &[u8; 32], message: &[u8]) -> Signature {
    let signature: Signed = SigningKey::from_slice(private).unwrap().sign(message);
    signature.to_bytes().into()
}

fn signed_by(private: &[u8; 32], manifest: &Manifest) -> Release {
    let bytes = encode(manifest);
    Release {
        signature: sign(private, &bytes),
        manifest: bytes,
        image: image(manifest.version[1]).to_vec(),
    }
}

fn with_keys<'a>(running: Slot, keys: &'a [(u32, [u8; PUBLIC_KEY_LEN])]) -> Device<'a, Keys<'a>> {
    let fake = device(running);
    Device {
        layout: fake.layout,
        progress: fake.progress,
        running,
        product: fake.product,
        board_revision: fake.board_revision,
        epoch: fake.epoch,
        bootloader: fake.bootloader,
        flash_layout: fake.flash_layout,
        verifier: Keys(keys),
    }
}

/// From the check of the manifest to the choice of the slot.
fn update(f: &mut Sim, device: &Device<Keys>, r: &Release) -> Result<(), Failure> {
    let mut f = device.limit(f, || ());
    let mut update = device.begin(&mut f, &r.manifest, &r.signature, |_| Ok(()))?;
    send(&mut f, &mut update, r)?;
    update.finish(&mut f)
}

#[test]
fn only_the_named_key_may_sign() {
    let (good, other) = (public(&TEST_KEY), public(&OTHER_TEST_KEY));
    let mut malformed = good;
    malformed[64] ^= 1;
    let message = b"a manifest";
    let signature = sign(&TEST_KEY, message);

    assert!(Keys(&[(5, good)]).verify(5, message, &signature));
    assert!(Keys(&[(4, other), (5, good)]).verify(5, message, &signature));
    for (why, keys) in [
        ("no key", &[][..]),
        ("another ID", &[(6, good)]),
        ("another key", &[(5, other)]),
        ("the right key has another ID", &[(5, other), (6, good)]),
        ("not a point on the curve", &[(5, malformed)]),
        ("only zeros", &[(5, [0; PUBLIC_KEY_LEN])]),
        ("only ones", &[(5, [0xFF; PUBLIC_KEY_LEN])]),
    ] {
        assert!(!Keys(keys).verify(5, message, &signature), "{why}");
    }
    let keys = [(5, good)];
    assert!(!Keys(&keys).verify(5, b"a Manifest", &signature));
    assert!(!Keys(&keys).verify(5, message, &[0; 64]));
    assert!(!Keys(&keys).verify(5, message, &[0xFF; 64]));
    for byte in 0..64 {
        let mut wrong = signature;
        wrong[byte] ^= 1;
        assert!(!Keys(&keys).verify(5, message, &wrong), "byte {byte}");
    }
}

#[test]
fn a_signed_update_runs_and_a_wrong_one_changes_nothing() {
    let keys = [(4, public(&OTHER_TEST_KEY)), (5, public(&TEST_KEY))];
    let good = signed_by(&TEST_KEY, &manifest(2));
    let mut f = from_cable();
    let before = f.data.clone();

    let mut wrong = vec![signed_by(&OTHER_TEST_KEY, &manifest(2))];
    // Every byte of the manifest and of the signature counts.
    for byte in 0..good.manifest.len() {
        let mut changed = good.clone();
        changed.manifest[byte] ^= 1;
        wrong.push(changed);
    }
    for byte in 0..64 {
        let mut changed = good.clone();
        changed.signature[byte] ^= 1;
        wrong.push(changed);
    }
    let first = with_keys(Slot::A, &keys);
    for r in &wrong {
        let result = update(&mut f, &first, r);
        let refusal = match result {
            Err(Error::Refused(refusal)) => refusal,
            other => panic!("{other:?}"),
        };
        // Some changes leave no manifest at all.
        assert!([Refusal::Signature, Refusal::Manifest].contains(&refusal));
    }
    let unknown = Manifest {
        key: 6,
        ..manifest(2)
    };
    let result = update(&mut f, &first, &signed_by(&TEST_KEY, &unknown));
    assert_eq!(result, Err(Error::Refused(Refusal::Signature)));
    assert!(f.log.is_empty() && f.data == before);

    // Slot A to slot B, then back to slot A with the other key.
    update(&mut f, &first, &good).unwrap();
    let (version, choice) = boot(&mut f);
    assert_eq!((version, choice.reason), (2, Reason::Trial));
    assert_eq!(choice.slot, Slot::B);
    let second = with_keys(Slot::B, &keys);
    let next = signed_by(
        &OTHER_TEST_KEY,
        &Manifest {
            key: 4,
            ..manifest(3)
        },
    );
    assert_eq!(update(&mut f, &second, &next), Err(ON_TRIAL));
    auris_boot::confirm(&mut second.limit(&mut f, || ()), &LAYOUT, Slot::B).unwrap();
    update(&mut f, &second, &next).unwrap();
    let (version, choice) = boot(&mut f);
    assert_eq!((version, choice.slot), (3, Slot::A));
    // It never confirms.
    assert_eq!(boot(&mut f).0, 2);
}

/// Cuts the power at every write and erase, with each kind of damage in turn.
#[test]
fn a_signed_update_survives_a_cut_at_every_write() {
    let keys = [(5, public(&TEST_KEY))];
    let device = with_keys(Slot::A, &keys);
    let r = signed_by(&TEST_KEY, &manifest(2));
    let start = from_cable();
    let mut whole = start.clone();
    update(&mut whole, &device, &r).unwrap();
    assert!(whole.log.len() > 70);
    for at in 0..whole.log.len() {
        let mut f = start.clone();
        f.left = Some((at, DAMAGE[at % DAMAGE.len()]));
        let cut = Error::Boot(BootError::Flash(RegionError::Flash(PowerCut)));
        assert_eq!(update(&mut f, &device, &r), Err(cut), "{at}");
        f.left = None;
        // The last cut may come after everything is written.
        if boot(&mut f).0 == 1 {
            update(&mut f, &device, &r).unwrap();
            assert_eq!(boot(&mut f).0, 2, "{at}");
        }
        auris_boot::confirm(&mut f, &LAYOUT, Slot::B).unwrap();
        assert_eq!(boot(&mut f).1.reason, Reason::Confirmed, "{at}");
    }
}

/// A program that names the wrong slot as the running one does not get past the first write.
#[test]
fn the_limit_holds_against_the_update_itself() {
    let keys = [(5, public(&TEST_KEY))];
    let right = with_keys(Slot::A, &keys);
    let mut f = from_cable();
    put(&mut f, Slot::B, 1);
    let before = f.data.clone();
    let wrong = with_keys(Slot::B, &keys);
    let r = signed_by(&TEST_KEY, &manifest(2));
    let mut limited = right.limit(&mut f, || ());
    let update = wrong.begin(&mut limited, &r.manifest, &r.signature, |_| Ok(()));
    let result = update.unwrap().write(&mut limited, 0, &r.image[..SECTOR]);
    let refused = BootError::Flash(RegionError::Refused(RangeError::Outside));
    assert_eq!(result.err(), Some(Error::Boot(refused)));
    let outside = Err(RegionError::Refused(RangeError::Outside));
    assert_eq!(limited.erase_sector(LAYOUT.slot(Slot::A)), outside);
    // The slot that runs is untouched.
    let own = LAYOUT.slot(Slot::A) as usize..LAYOUT.slot(Slot::B) as usize;
    assert!(f.data[own.clone()] == before[own]);
}

/// Tries every sector of flash. The sectors next to the progress belong to others.
#[test]
fn the_limit_opens_only_the_parts_of_this_device() {
    for running in Slot::ALL {
        let mut f = from_cable();
        let sectors = (0..f.data.len() as u32).step_by(SECTOR);
        let device = device(running);
        let mut limited = device.limit(&mut f, || ());
        for at in sectors {
            let parts = [LAYOUT.slot_region(running.other()), PROGRESS, CHOICE];
            let inside = |part: &Region| (part.start..part.end).contains(&at);
            let wanted = if parts.iter().any(inside) {
                Ok(())
            } else {
                Err(RegionError::Refused(RangeError::Outside))
            };
            assert_eq!(limited.erase_sector(at), wanted, "{running:?} {at:#x}");
        }
    }
}
