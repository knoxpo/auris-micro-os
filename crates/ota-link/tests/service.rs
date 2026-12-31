//! The device's side, with simulated flash and the real signature check.

#[path = "../../ota/tests/common/mod.rs"]
mod common;

use auris_boot::{Error as BootError, Layout, Slot};
use auris_ota::{Device, Keys, NotReady, PUBLIC_KEY_LEN};
use auris_ota_link::{
    self as link, BUFFER, PART, Reason, Receiver, Reply, Request, Service, State, release_id,
};
use common::*;
use p256::ecdsa::{Signature as Signed, SigningKey, signature::Signer};

const KEY: [u8; 32] = *b"a key for these tests, no secret";

fn signing_key() -> SigningKey {
    SigningKey::from_slice(&KEY).unwrap()
}

fn public_key() -> [u8; PUBLIC_KEY_LEN] {
    let point = signing_key().verifying_key().to_encoded_point(false);
    point.as_bytes().try_into().unwrap()
}

fn signed(version: u16) -> Release {
    let mut release = release(version);
    let signature: Signed = signing_key().sign(&release.manifest);
    release.signature = signature.to_bytes().into();
    release
}

/// A device that runs, with what lasts over a restart in `flash`.
struct Running {
    flash: Sim,
    slot: Slot,
    line: Receiver<BUFFER>,
    service: Service,
    ready: Result<(), NotReady>,
    number: u16,
    /// How many signatures it had to check.
    checks: usize,
}

impl Running {
    fn new(flash: Sim) -> Self {
        Self {
            flash,
            slot: Slot::A,
            line: Receiver::new(),
            service: Service::new(),
            ready: Ok(()),
            number: 0,
            checks: 0,
        }
    }

    fn device<'a>(slot: Slot, keys: &'a [(u32, [u8; PUBLIC_KEY_LEN])]) -> Device<'a, Keys<'a>> {
        let other = device(slot);
        Device {
            layout: other.layout,
            progress: other.progress,
            running: other.running,
            product: other.product,
            board_revision: other.board_revision,
            epoch: other.epoch,
            bootloader: other.bootloader,
            flash_layout: other.flash_layout,
            verifier: Keys(keys),
        }
    }

    /// Returns what the device sends.
    fn send(&mut self, bytes: &[u8]) -> Vec<u8> {
        let keys = [(5, public_key())];
        let device = Self::device(self.slot, &keys);
        let mut sent = Vec::new();
        for &byte in bytes {
            let Some(frame) = self.line.take(byte) else {
                continue;
            };
            self.service.take(
                &frame,
                &device,
                &mut self.flash,
                || (),
                || self.ready,
                |reply, checked| {
                    self.checks += usize::from(checked);
                    sent.extend(reply);
                },
            );
        }
        sent
    }

    fn ask(&mut self, request: Request) -> Reply<'static> {
        self.number += 1;
        let mut buffer = [0; 5000];
        let bytes = link::encode(&mut buffer, request.kind(), self.number, |to| {
            request.write(to)
        });
        let sent = self.send(bytes.unwrap());
        let mut receiver = Receiver::<200>::new();
        let mut replies = Vec::new();
        for byte in sent {
            if let Some(frame) = receiver.take(byte) {
                assert_eq!(frame.number, self.number);
                replies.push(match Reply::read(&frame).unwrap() {
                    Reply::Status {
                        version,
                        state,
                        product,
                    } => {
                        assert_eq!(product, "lamp");
                        Reply::Status {
                            version,
                            state,
                            product: "lamp",
                        }
                    }
                    Reply::Ready {
                        release,
                        next,
                        part,
                    } => Reply::Ready {
                        release,
                        next,
                        part,
                    },
                    Reply::Done { release } => Reply::Done { release },
                    Reply::Refused(reason) => Reply::Refused(reason),
                });
            }
        }
        assert_eq!(replies.len(), 1, "one reply for each request");
        replies[0]
    }

    fn offer(&mut self, release: &Release) -> Reply<'static> {
        self.ask(Request::Offer {
            signature: &release.signature,
            manifest: &release.manifest,
        })
    }

    fn part(&mut self, release: &Release, at: u32) -> Reply<'static> {
        let end = (at as usize + PART).min(release.image.len());
        self.ask(Request::Part {
            release: release_id(&release.manifest),
            offset: at,
            data: &release.image[at as usize..end],
        })
    }

    fn finish(&mut self, release: &Release) -> Reply<'static> {
        self.ask(Request::Finish {
            release: release_id(&release.manifest),
        })
    }

    /// Sends the parts from here up to `end`, and returns the last reply.
    fn parts(&mut self, release: &Release, end: u32) -> Reply<'static> {
        let mut reply = self.offer(release);
        while let Reply::Ready { next, .. } = reply
            && next < end
        {
            reply = self.part(release, next);
        }
        reply
    }

    fn restart(&mut self) {
        self.slot = boot(&mut self.flash).1.slot;
        self.line = Receiver::new();
        self.service = Service::new();
    }

    fn status(&mut self) -> (u16, State) {
        match self.ask(Request::Hello) {
            Reply::Status { version, state, .. } => (version[1], state),
            other => panic!("{other:?}"),
        }
    }

    fn confirm(&mut self) {
        auris_boot::confirm(&mut self.flash, &LAYOUT, self.slot).unwrap();
    }
}

fn ready(release: &Release, next: u32) -> Reply<'static> {
    Reply::Ready {
        release: release_id(&release.manifest),
        next,
        part: PART as u16,
    }
}

const REFUSED: fn(Reason) -> Reply<'static> = Reply::Refused;

#[test]
fn a_release_arrives_and_starts() {
    let mut device = Running::new(from_cable());
    let new = signed(2);
    assert_eq!(device.status(), (1, State::Good));
    assert_eq!(device.parts(&new, SIZE), ready(&new, SIZE));
    assert!(!device.service.is_selected());
    let done = Reply::Done {
        release: release_id(&new.manifest),
    };
    assert_eq!(device.finish(&new), done);
    assert!(device.service.is_selected());
    assert_eq!(device.status(), (1, State::Restarting));
    // Every reply can get lost, so every request can come again.
    for _ in 0..3 {
        assert_eq!(device.finish(&new), done);
        assert_eq!(device.offer(&new), done);
        assert_eq!(device.part(&new, 0), done);
    }
    device.restart();
    assert_eq!(device.status(), (2, State::OnTrial));
    assert_eq!(device.offer(&signed(3)), REFUSED(Reason::OnTrial));
    device.confirm();
    assert_eq!(device.status(), (2, State::Good));
    device.restart();
    assert_eq!(device.status(), (2, State::Good));
}

#[test]
fn a_doubled_early_or_late_part_changes_nothing() {
    let mut device = Running::new(from_cable());
    let (new, other) = (signed(2), signed(3));
    let part = PART as u32;
    assert_eq!(device.part(&new, 0), REFUSED(Reason::NoOffer));
    assert_eq!(device.finish(&new), REFUSED(Reason::NoOffer));
    assert_eq!(device.parts(&new, 2 * part), ready(&new, 2 * part));
    let writes = device.flash.log.len();
    for at in [0, part, 3 * part, SIZE - 4] {
        assert_eq!(device.part(&new, at), ready(&new, 2 * part), "{at}");
    }
    assert_eq!(device.finish(&new), ready(&new, 2 * part));
    assert_eq!(device.offer(&new), ready(&new, 2 * part));
    // A part of another release, at the right place.
    assert_eq!(device.part(&other, 2 * part), REFUSED(Reason::NoOffer));
    let odd = Request::Part {
        release: release_id(&new.manifest),
        offset: 2 * part,
        data: &[1; 3],
    };
    assert_eq!(device.ask(odd), REFUSED(Reason::Part));
    assert_eq!(device.flash.log.len(), writes, "something was written");
    assert_eq!(device.parts(&new, SIZE), ready(&new, SIZE));
}

/// None of these may write or erase anything.
#[test]
fn what_does_not_fit_is_refused() {
    let mut device = Running::new(from_cable());
    let change = |change: &dyn Fn(&mut auris_ota::Manifest)| {
        let mut manifest = manifest(2);
        change(&mut manifest);
        let manifest = encode(&manifest);
        let signature: Signed = signing_key().sign(&manifest);
        Release {
            manifest,
            signature: signature.to_bytes().into(),
            image: image(2).to_vec(),
        }
    };
    let mut wrong_key = signed(2);
    let other = SigningKey::from_slice(b"another key for tests, no secret").unwrap();
    let signature: Signed = other.sign(&wrong_key.manifest);
    wrong_key.signature = signature.to_bytes().into();
    let mut changed = signed(2);
    changed.manifest = change(&|m| m.release = 9).manifest;
    let mut cut = signed(2);
    cut.manifest.pop();
    for (release, reason) in [
        (wrong_key, Reason::Signature),
        (changed, Reason::Signature),
        (cut, Reason::Manifest),
        (change(&|m| m.key = 6), Reason::Signature),
        (change(&|m| m.product = "clock"), Reason::Product),
        (change(&|m| m.target ^= 1), Reason::Target),
        (change(&|m| m.size = 0x0100_0000), Reason::Size),
        (change(&|m| m.size = LAYOUT.max_image() + 4), Reason::Size),
        (change(&|m| m.version = [0, 1, 0]), Reason::SameVersion),
        (change(&|m| m.version = [0, 0, 9]), Reason::OlderVersion),
        (change(&|m| m.epoch = 1), Reason::OlderEpoch),
    ] {
        let checks = device.checks;
        assert_eq!(device.offer(&release), REFUSED(reason));
        assert_eq!(device.part(&release, 0), REFUSED(Reason::NoOffer));
        // The device rests after each.
        assert_eq!(device.checks, checks + 1);
    }
    for (not_ready, reason) in [
        (NotReady::Busy, Reason::Busy),
        (NotReady::Power, Reason::Power),
        (NotReady::OutputActive, Reason::OutputActive),
    ] {
        device.ready = Err(not_ready);
        assert_eq!(device.offer(&signed(2)), REFUSED(reason));
    }
    assert_eq!(device.flash.log, [], "a refusal changed flash");
}

/// The program can say no at any time. It keeps what is there, and goes on later.
#[test]
fn a_no_in_the_middle_changes_nothing() {
    let mut device = Running::new(from_cable());
    let new = signed(2);
    let half = 4 * PART as u32;
    device.parts(&new, half);
    let changes = device.flash.log.len();
    device.ready = Err(NotReady::OutputActive);
    let no = REFUSED(Reason::OutputActive);
    assert_eq!(device.part(&new, half), no);
    assert_eq!(device.offer(&new), no);
    assert_eq!(device.flash.log.len(), changes);
    device.ready = Ok(());
    assert_eq!(device.part(&new, half), ready(&new, half + PART as u32));
    device.parts(&new, SIZE);
    let changes = device.flash.log.len();
    device.ready = Err(NotReady::Busy);
    assert_eq!(device.finish(&new), REFUSED(Reason::Busy));
    assert_eq!(device.flash.log.len(), changes);
    assert!(!device.service.is_selected());
    device.ready = Ok(());
    assert!(matches!(device.finish(&new), Reply::Done { .. }));
    // Asked again, it was all one offer.
    assert_eq!(device.checks, 1);
}

/// Without a restart in between.
#[test]
fn another_release_can_follow() {
    let mut device = Running::new(from_cable());
    let (first, second) = (signed(2), signed(3));
    let half = 70 * PART as u32;
    device.parts(&first, half);
    assert_eq!(device.offer(&second), ready(&second, 0));
    assert_eq!(device.part(&first, half), REFUSED(Reason::NoOffer));
    device.parts(&second, SIZE);
    assert!(matches!(device.finish(&second), Reply::Done { .. }));
    // Also after one was selected.
    let third = signed(4);
    assert_eq!(device.offer(&third), ready(&third, 0));
    assert!(!device.service.is_selected());
    device.parts(&third, SIZE);
    assert!(matches!(device.finish(&third), Reply::Done { .. }));
    device.restart();
    assert_eq!(device.status(), (4, State::OnTrial));
}

/// Two releases in turn, as somebody without the key can send them.
#[test]
fn many_offers_do_not_wear_out_flash() {
    let mut device = Running::new(from_cable());
    put(&mut device.flash, Slot::B, 0);
    let (first, second) = (signed(2), signed(3));
    device.parts(&first, 65 * 1024);
    let changes = device.flash.log.len();
    for _ in 0..20 {
        device.offer(&second);
        device.offer(&first);
    }
    assert_eq!(device.flash.log.len(), changes);
}

/// The release is named by a CRC-32, which anybody can meet with other bytes.
#[test]
fn the_same_checksum_is_not_the_same_release() {
    let mut device = Running::new(from_cable());
    let new = signed(2);
    let wanted = release_id(&new.manifest);
    let mut forged = b"somebody else made this".to_vec();
    forged.extend(four_bytes_for(&forged, wanted));
    assert_eq!(release_id(&forged), wanted);
    let forged = Release {
        manifest: forged,
        signature: [0; 64],
        image: Vec::new(),
    };
    device.parts(&new, SIZE);
    assert_eq!(device.offer(&forged), REFUSED(Reason::Manifest));
    device.finish(&new);
    assert_eq!(device.offer(&forged), REFUSED(Reason::Manifest));
    assert!(matches!(device.offer(&new), Reply::Done { .. }));
}

/// The bytes that give `start` this CRC-32 when they follow it.
fn four_bytes_for(start: &[u8], wanted: u32) -> [u8; 4] {
    // The CRC with four zeros behind, and what each bit of them changes in it.
    let with = |last: u32| release_id(&[start, &last.to_le_bytes()].concat());
    let zero = with(0);
    let (mut left, mut found) = (zero ^ wanted, 0);
    let mut rows: Vec<(u32, u32)> = (0..32).map(|i| (with(1 << i) ^ zero, 1 << i)).collect();
    for bit in 0..32 {
        let at = rows.iter().position(|(crc, _)| crc >> bit & 1 == 1);
        let row = rows.swap_remove(at.unwrap());
        for other in &mut rows {
            if other.0 >> bit & 1 == 1 {
                *other = (other.0 ^ row.0, other.1 ^ row.1);
            }
        }
        if left >> bit & 1 == 1 {
            left ^= row.0;
            found ^= row.1;
        }
    }
    found.to_le_bytes()
}

#[test]
fn a_changed_image_is_never_selected() {
    let mut device = Running::new(from_cable());
    let good = signed(2);
    let mut bad = good.clone();
    bad.image[70_000] ^= 1;
    device.parts(&bad, SIZE);
    assert_eq!(device.finish(&bad), REFUSED(Reason::WrongImage));
    assert!(!device.service.is_selected());
    device.restart();
    assert_eq!(device.status(), (1, State::Good));
    // It begins at zero again, and the right bytes work.
    assert_eq!(device.offer(&good), ready(&good, 0));
    device.parts(&good, SIZE);
    assert!(matches!(device.finish(&good), Reply::Done { .. }));
}

/// The device restarts after 0, 5, 10 and more parts. Then it goes on from the last 64 KiB that it
/// saved.
#[test]
fn a_restart_at_any_part_is_no_problem() {
    let new = signed(2);
    let (part, all) = (PART as u32, SIZE.div_ceil(PART as u32));
    let mut start = Running::new(from_cable());
    for count in (0..all).step_by(5).chain([all]) {
        let sent = (count * part).min(SIZE);
        assert_eq!(start.parts(&new, sent), ready(&new, sent));
        let mut device = Running::new(start.flash.clone());
        device.restart();
        let next = sent.min(SIZE - 4);
        assert_eq!(device.part(&new, next), REFUSED(Reason::NoOffer));
        let saved = if sent == SIZE {
            SIZE
        } else {
            sent / 0x1_0000 * 0x1_0000
        };
        assert_eq!(device.offer(&new), ready(&new, saved));
        assert_eq!(device.parts(&new, SIZE), ready(&new, SIZE));
        assert!(matches!(device.finish(&new), Reply::Done { .. }));
        device.restart();
        assert_eq!(device.status(), (2, State::OnTrial));
    }
}

/// The power goes at every fifth write and erase. Some version always starts, and the update
/// can always go on.
#[test]
fn a_power_cut_during_a_transfer_is_no_problem() {
    let new = signed(2);
    let mut whole = Running::new(from_cable());
    whole.parts(&new, SIZE);
    whole.finish(&new);
    let writes = whole.flash.log.len();
    for cut in (0..writes).step_by(5).chain(writes - 6..writes) {
        let mut device = Running::new(from_cable());
        device.flash.left = Some((cut, DAMAGE[cut % 4]));
        let mut reply = device.parts(&new, SIZE);
        if matches!(reply, Reply::Ready { .. }) {
            reply = device.finish(&new);
        }
        assert!(matches!(reply, Reply::Refused(Reason::Flash)), "{cut}");
        device.flash.left = None;
        device.restart();
        if device.status() == (2, State::OnTrial) {
            continue;
        }
        assert_eq!(device.status(), (1, State::Good), "{cut}");
        device.parts(&new, SIZE);
        assert!(matches!(device.finish(&new), Reply::Done { .. }), "{cut}");
    }
}

/// Nano, and a device without a place for the progress.
#[test]
fn one_slot_takes_no_update() {
    let keys = [(5, public_key())];
    let mut flash = from_cable();
    let mut service = Service::new();
    let release = signed(2);
    let one_slot = Device {
        layout: Layout {
            slot_b: None,
            ..LAYOUT
        },
        progress: None,
        ..Running::device(Slot::A, &keys)
    };
    let mut ask = |request: Request| {
        let mut buffer = [0; 5000];
        let bytes = link::encode(&mut buffer, request.kind(), 1, |to| request.write(to)).unwrap();
        let (mut line, mut sent) = (Receiver::<BUFFER>::new(), Vec::new());
        for &byte in bytes {
            let Some(frame) = line.take(byte) else {
                continue;
            };
            let answer = |reply: &[u8], _| sent = reply.to_vec();
            service.take(&frame, &one_slot, &mut flash, || (), || Ok(()), answer);
        }
        let mut receiver = Receiver::<200>::new();
        let (last, start) = sent.split_last().unwrap();
        assert!(start.iter().all(|&b| receiver.take(b).is_none()));
        format!("{:?}", Reply::read(&receiver.take(*last).unwrap()).unwrap())
    };
    let status = r#"Status { version: [0, 1, 0], state: Good, product: "lamp" }"#;
    assert_eq!(ask(Request::Hello), status);
    let offer = Request::Offer {
        signature: &release.signature,
        manifest: &release.manifest,
    };
    assert_eq!(ask(offer), "Refused(NoUpdates)");
    assert_eq!(flash.log, []);
}

/// Bytes that a program would never send.
#[test]
fn noise_gets_no_answer_and_no_flash() {
    let mut device = Running::new(from_cable());
    let mut x = 1u32;
    let noise: Vec<u8> = std::iter::repeat_with(|| {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        if x >> 28 == 0 { 0 } else { (x >> 16) as u8 }
    })
    .take(300_000)
    .collect();
    assert_eq!(device.send(&noise), []);
    assert_eq!(device.flash.log, []);
    device.send(&[0]);
    assert_eq!(device.status(), (1, State::Good));
}

#[test]
fn a_trial_that_is_not_confirmed_goes_back() {
    let mut device = Running::new(from_cable());
    let new = signed(2);
    device.parts(&new, SIZE);
    device.finish(&new);
    device.restart();
    assert_eq!(device.status(), (2, State::OnTrial));
    device.restart();
    assert_eq!(device.status(), (1, State::Good));
    assert_eq!(
        auris_boot::confirm(&mut device.flash, &LAYOUT, Slot::B),
        Err(BootError::NotOnTrial)
    );
}
