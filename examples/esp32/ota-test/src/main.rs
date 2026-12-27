//! Updates itself from its own slot, so nothing has to arrive from outside:
//!
//! `scripts/run.sh ota-test 90 "ota tests done"`
//!
//! It copies its running image to the other slot as a newer version, signed with a test key, and
//! restarts five times. The second version confirms itself. The third one does not, so the
//! bootloader goes back. Wrong updates are refused on the way.
//!
//! It erases the other slot, then the one it was started from, the slot choice, the progress of
//! updates and the test sector, which holds how far the test is. In Lite, that is the first sector of
//! the settings. It does not build for Nano, which has one slot. At its end, both slots
//! hold this program, and the confirmed one starts. It runs again only after it is written again.
//! Cutting the power is not part of it.
#![no_std]
#![no_main]

use core::{
    panic::PanicInfo,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

use auris_boot::{
    Error as BootError, Flash, ImageRecord, RangeError, Region, RegionError, RegionFlash, Slot,
};
use auris_chip_esp32::{
    BOOTLOADER, CRASH_AND_LOGS, FLASH, LAYOUT, SETTINGS, TEST_SECTOR,
    console::Console,
    flash::{FlashError, RomFlash, running_slot},
    image,
    reset::{self, Reset},
    watchdog,
};
use auris_kernel::*;
use auris_kernel_esp32::flash::WindowedFlash;
use auris_ota::{
    Boards, Device, Error, Keys, MAX_MANIFEST, Manifest, PUBLIC_KEY_LEN, Refusal, SAVE_EVERY,
    Signature, Update,
};
use auris_runtime_esp32::println;
use p256::ecdsa::{Signature as Signed, SigningKey, signature::Signer};
use sha2::{Digest, Sha256};

auris_runtime_esp32::entry!(main);

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    auris_runtime_esp32::on_panic(info)
}

/// Private keys for this test alone. Anybody can read them, so no product may ever accept them.
const TEST_KEY: &[u8; 32] = b"auris ota-test key, not a secret";
const WRONG_TEST_KEY: &[u8; 32] = b"another auris ota-test key, same";
const KEY_ID: u32 = 1;

const SECTOR: u32 = LAYOUT.sector_size;
// Two slots and a place for the progress, or no build.
const NO_UPDATES: &str = "this layout has one slot, so a program there cannot update itself";
const SLOT_CHOICE: Region = FLASH.slot_choice().expect(NO_UPDATES);
const UPDATE_PROGRESS: Region = FLASH.update_progress.expect(NO_UPDATES);
/// The bytes of an image come in parts of this size, as from a link.
const PART: usize = 1024;
/// Where the first try stops. Progress was saved at 64 KiB.
const BREAK: u32 = SAVE_EVERY + 3 * SECTOR;

// In the test sector. Each word goes from ones to zeros once, so nothing is erased on the way.
/// One word for each start.
const STARTS: u32 = TEST_SECTOR.start;
const MAX_STARTS: usize = 16;
/// The slot and the version that the test began with.
const BEGAN_WITH: u32 = STARTS + 0x40;
const FAILED: u32 = STARTS + 0x80;
const DONE: u32 = STARTS + 0x84;
/// One word for each start that restarted as planned. A panic restarts the chip in the same way.
const ENDED: u32 = STARTS + 0xC0;
const SET: [u8; 4] = [0; 4];

type Problem = RegionError<FlashError>;
type Outcome<T = ()> = Result<T, Error<Problem>>;

const OUTSIDE: Problem = RegionError::Refused(RangeError::Outside);

static ANY_FAILED: AtomicBool = AtomicBool::new(false);

/// Prints one result and notes a failure.
fn check(passed: bool, name: &str) {
    println!("{} {name}", if passed { "pass" } else { "FAIL" });
    if !passed {
        ANY_FAILED.store(true, Relaxed);
    }
}

static STACK: Stack<16384> = Stack::new();
static THREAD: Thread = Thread::new("ota", Priority::new(5), &STACK, run);

fn main() -> ! {
    // Each start has this long. After a hang, the next start finds the wrong reason and ends.
    watchdog::start(60);
    static THREADS: [&Thread; 1] = [&THREAD];
    start(&THREADS)
}

fn run(cx: ThreadCx) -> ! {
    // SAFETY: nothing else uses flash commands, and the windows mask the interrupts.
    let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
    let new = just_written(&mut flash);
    let mut place = RegionFlash::new(&mut flash, TEST_SECTOR, SECTOR, || ());
    match new.and_then(|new| next_start(&mut place, new)) {
        Ok(None) => println!("ota-test ended before. Write it again to repeat it"),
        Ok(Some(number)) => {
            let goes_on = step(&cx, &mut place, number).unwrap_or_else(|e| {
                println!("     stopped by {e:?}");
                check(false, "no error");
                false
            });
            end_start(&mut place, number, goes_on);
        }
        Err(e) => println!("FAIL {e:?}\nota tests done, FAILED"),
    }
    watchdog::stop();
    loop {
        cx.sleep(Duration::from_millis(1000));
    }
}

/// Whether no slot was ever chosen, as after writing the test. In Lite, the test sector is part of
/// the settings, so writing the test does not empty it.
fn just_written(flash: &mut impl Flash<Error = FlashError>) -> Result<bool, Problem> {
    let mut sector = SLOT_CHOICE.start;
    while sector < SLOT_CHOICE.end {
        let mut bytes = [0; 32];
        flash.read(sector, &mut bytes)?;
        if bytes != [0xFF; 32] {
            return Ok(false);
        }
        sector += SECTOR;
    }
    Ok(true)
}

/// Counts this start. None if the test has ended before, and was not written again since.
fn next_start(
    place: &mut impl Flash<Error = Problem>,
    new: bool,
) -> Result<Option<usize>, Problem> {
    let power_on = reset::reason() == Reset::PowerOn;
    if is_set(place, DONE)? && !(new && power_on) {
        return Ok(None);
    }
    // Also after a power cut in the middle of the test, which then begins again from here.
    if power_on {
        place.erase_sector(TEST_SECTOR.start)?;
    }
    for number in 0..MAX_STARTS {
        let word = STARTS + 4 * number as u32;
        if !is_set(place, word)? {
            place.program(word, &SET)?;
            return Ok(Some(number));
        }
    }
    Ok(Some(MAX_STARTS))
}

fn is_set(place: &mut impl Flash<Error = Problem>, word: u32) -> Result<bool, Problem> {
    let mut bytes = [0xFF; 4];
    place.read(word, &mut bytes)?;
    Ok(bytes == SET)
}

/// Restarts, or ends the test and says how it went.
fn end_start(place: &mut impl Flash<Error = Problem>, number: usize, goes_on: bool) {
    if let Some(thread) = (0..MAX_THREADS).filter_map(info).find(|t| t.name == "ota") {
        println!("     {} bytes of stack used", thread.stack_used);
    }
    let noted = !ANY_FAILED.load(Relaxed) || place.program(FAILED, &SET).is_ok();
    if goes_on && noted && place.program(ENDED + 4 * number as u32, &SET).is_ok() {
        println!("     restarting");
        Console::flush();
        watchdog::reset()
    }
    let good = noted && !goes_on && is_set(place, FAILED) == Ok(false);
    // A test that failed does not repeat itself either.
    let ended = place.program(DONE, &SET).is_ok();
    println!(
        "ota tests done, {}",
        if good && ended {
            "all passed"
        } else {
            "FAILED"
        }
    );
}

/// What runs now, and what it needs for an update.
struct Here<'a> {
    cx: &'a ThreadCx,
    device: Device<'a, Keys<'a>>,
    image: ImageRecord,
}

/// Does what belongs to this start. Returns whether another one follows.
fn step(cx: &ThreadCx, place: &mut impl Flash<Error = Problem>, number: usize) -> Outcome<bool> {
    let Some(running) = running_slot() else {
        check(false, "started from a slot");
        return Ok(false);
    };
    // SAFETY: as in `run`. Each window belongs to one of the two.
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    let bootloader = image::bootloader_number(&mut flash)
        .map_err(|e| BootError::Flash(RegionError::Flash(e)))?;
    if number == 0 {
        println!("     the bootloader has the number {bootloader}");
        check(bootloader > 0, "the bootloader has a number");
    }
    let keys = [(KEY_ID, public(TEST_KEY))];
    let device = Device {
        layout: LAYOUT,
        progress: Some(UPDATE_PROGRESS),
        running,
        product: "ota-test",
        board_revision: 1,
        epoch: 0,
        bootloader,
        flash_layout: 1,
        verifier: Keys(&keys),
    };
    let mut flash = device.limit(&mut flash, || ());
    let image = auris_boot::check_image(&mut flash, &LAYOUT, running)
        .map_err(BootError::Flash)?
        .ok_or(BootError::InvalidImage)?;
    let reason = reset::reason();
    println!(
        "start {number}: slot {running:?}, version {:?}, after {reason:?}",
        image.version
    );

    if let Some(last) = number.checked_sub(1) {
        let ended = is_set(place, ENDED + 4 * last as u32).map_err(BootError::Flash)?;
        check(ended, "the last start ended as planned");
        if !ended {
            return Ok(false);
        }
    }
    let (began_in, first) = if number == 0 {
        keep_start(place, running, image.version).map_err(BootError::Flash)?;
        (running, image.version)
    } else {
        began_with(place).map_err(BootError::Flash)?
    };
    let newer = |by| [first[0], first[1], first[2].saturating_add(by)];
    let (slot, version, name) = match number {
        0 => (began_in, first, "runs from a slot"),
        1 => (
            began_in,
            first,
            "a restart in the middle of an update changes nothing",
        ),
        2 => (
            began_in.other(),
            newer(1),
            "the new version runs, from the other slot",
        ),
        3 => (
            began_in.other(),
            newer(1),
            "the confirmed version starts again",
        ),
        4 => (
            began_in,
            newer(2),
            "the third version runs, from the first slot",
        ),
        _ => (
            began_in.other(),
            newer(1),
            "without a confirmation, the last version comes back",
        ),
    };
    // In the emulator, a watchdog that the ROM starts sometimes resets once more, before the
    // bootloader runs. On a chip that would be a fault.
    let restarted =
        reason == Reset::Software || (reset::emulated() && reason == Reset::TimerWatchdog);
    let right =
        number <= 5 && (running, image.version) == (slot, version) && (number == 0 || restarted);
    check(right, name);
    if !right {
        return Ok(false);
    }

    let here = Here { cx, device, image };
    let flash = &mut flash;
    match number {
        0 => {
            // After a power cut in an earlier run, this could be a version on trial.
            match auris_boot::confirm(flash, &LAYOUT, running) {
                Ok(()) | Err(BootError::NotOnTrial) => {}
                Err(e) => return Err(e.into()),
            }
            here.refusals(flash)?;
            here.changed_image(flash, newer(1))?;

            let mut update = here.begin(flash, &here.manifest(newer(1)))?;
            check(update.written() == 0, "another manifest starts from zero");
            check(
                image.length > BREAK,
                "the image is long enough to stop on the way",
            );
            here.send(flash, &mut update, BREAK, None)?;
            println!("     stops after {} KiB", update.written() / 1024);
        }
        1 => {
            let mut update = here.begin(flash, &here.manifest(newer(1)))?;
            println!("     goes on after {} KiB", update.written() / 1024);
            check(
                update.written() == SAVE_EVERY,
                "goes on where the progress was saved",
            );
            here.send(flash, &mut update, image.length, None)?;
            here.finish(flash, &mut update)?;
        }
        2 => {
            check(here.is_on_trial(flash), "on trial, so no update can begin");
            let confirmed = auris_boot::confirm(flash, &LAYOUT, running);
            check(confirmed == Ok(()), "confirms itself");
        }
        3 => {
            let mut update = here.begin(flash, &here.manifest(newer(2)))?;
            here.send(flash, &mut update, image.length, None)?;
            here.finish(flash, &mut update)?;
        }
        4 => {
            check(
                here.is_on_trial(flash),
                "on trial again, and does not confirm",
            );
        }
        _ => {
            let failed = auris_boot::check_image(flash, &LAYOUT, running.other())
                .map_err(BootError::Flash)?;
            check(
                failed.is_some_and(|image| image.version == newer(2)),
                "the version that failed is whole, and still does not start",
            );
        }
    }
    Ok(number < 5)
}

fn keep_start(
    place: &mut impl Flash<Error = Problem>,
    slot: Slot,
    version: [u16; 3],
) -> Result<(), Problem> {
    let mut bytes = [slot as u8; 8];
    for (to, part) in bytes[2..].chunks_mut(2).zip(version) {
        to.copy_from_slice(&part.to_le_bytes());
    }
    place.program(BEGAN_WITH, &bytes)
}

fn began_with(place: &mut impl Flash<Error = Problem>) -> Result<(Slot, [u16; 3]), Problem> {
    let mut b = [0; 8];
    place.read(BEGAN_WITH, &mut b)?;
    let slot = if b[0] == Slot::A as u8 {
        Slot::A
    } else {
        Slot::B
    };
    let part = |at: usize| u16::from_le_bytes([b[at], b[at + 1]]);
    Ok((slot, [part(2), part(4), part(6)]))
}

fn signing_key(private: &[u8; 32]) -> SigningKey {
    SigningKey::from_slice(private).expect("the test keys are valid")
}

fn public(private: &[u8; 32]) -> [u8; PUBLIC_KEY_LEN] {
    let point = signing_key(private).verifying_key().to_encoded_point(false);
    point.as_bytes().try_into().expect("a point has 65 bytes")
}

fn encode<'b>(manifest: &Manifest, buffer: &'b mut [u8; MAX_MANIFEST]) -> &'b [u8] {
    manifest.encode(buffer).expect("the texts are allowed")
}

fn sign(private: &[u8; 32], message: &[u8]) -> Signature {
    let signature: Signed = signing_key(private).sign(message);
    signature.to_bytes().into()
}

impl Here<'_> {
    /// The running image, as a release of this version.
    fn manifest(&self, version: [u16; 3]) -> Manifest<'static> {
        Manifest {
            product: "ota-test",
            boards: Boards::new(&[1]).expect("one revision is allowed"),
            target: self.image.target,
            size: self.image.length,
            sha256: self.image.sha256,
            version,
            epoch: 0,
            oldest_bootloader: self.device.bootloader,
            settings: 1,
            flash_layout: 1,
            release: 1,
            build: "copy",
            key: KEY_ID,
        }
    }

    fn millis_since(&self, start: Instant) -> u64 {
        (self.cx.now() - start).as_micros() / 1000
    }

    fn begin(&self, flash: &mut impl Flash<Error = Problem>, m: &Manifest) -> Outcome<Update> {
        let mut buffer = [0; MAX_MANIFEST];
        let bytes = encode(m, &mut buffer);
        let signature = sign(TEST_KEY, bytes);
        let start = self.cx.now();
        let update = self.device.begin(flash, bytes, &signature, |_| Ok(()))?;
        println!("time begin: {} ms", self.millis_since(start));
        Ok(update)
    }

    /// Copies the running image up to `end`, which is a multiple of the sector size or the end of
    /// the image. Turns one bit of the byte at `change`.
    fn send(
        &self,
        flash: &mut impl Flash<Error = Problem>,
        update: &mut Update,
        end: u32,
        change: Option<u32>,
    ) -> Outcome {
        let from = LAYOUT.slot(self.device.running);
        let first = update.written();
        let (mut total, mut longest) = (0, 0);
        let mut part = [0; PART];
        while update.written() < end {
            let at = update.written();
            let part = &mut part[..PART.min((end - at) as usize)];
            flash.read(from + at, part).map_err(BootError::Flash)?;
            if let Some(byte) = change.and_then(|c| part.get_mut(c.checked_sub(at)? as usize)) {
                *byte ^= 1;
            }
            let start = self.cx.now();
            update.write(flash, at, part)?;
            let took = (self.cx.now() - start).as_micros();
            total += took;
            longest = longest.max(took);
        }
        println!(
            "time write: {} bytes in {} ms, the longest part of {PART} in {longest} us",
            end - first,
            total / 1000
        );
        Ok(())
    }

    fn finish(&self, flash: &mut impl Flash<Error = Problem>, update: &mut Update) -> Outcome {
        let start = self.cx.now();
        let result = update.finish(flash);
        println!("time finish: {} ms", self.millis_since(start));
        check(
            result.is_ok(),
            "the whole image is right, and its slot is selected",
        );
        result
    }

    fn is_on_trial(&self, flash: &mut impl Flash<Error = Problem>) -> bool {
        let [major, minor, patch] = self.image.version;
        let next = self.manifest([major, minor, patch.saturating_add(1)]);
        self.begin(flash, &next).err() == Some(Error::Boot(BootError::NotConfirmed))
    }

    /// One wrong thing at a time. None of them may change the flash.
    fn refusals(&self, flash: &mut impl Flash<Error = Problem>) -> Outcome {
        let before = self.fingerprint(flash)?;
        let [major, minor, patch] = self.image.version;
        let good = self.manifest([major, minor, patch.saturating_add(1)]);
        let mut buffer = [0; MAX_MANIFEST];
        let signed = encode(&good, &mut buffer);
        let signature = sign(TEST_KEY, signed);

        let mut refused = |bytes: &[u8], signature: &Signature, refusal, name| {
            let result = self.device.begin(flash, bytes, signature, |_| Ok(()));
            check(result.err() == Some(Error::Refused(refusal)), name);
        };
        let wrong = sign(WRONG_TEST_KEY, signed);
        refused(signed, &wrong, Refusal::Signature, "refuses a wrong key");

        let mut buffer = [0; MAX_MANIFEST];
        let changed = encode(&Manifest { release: 2, ..good }, &mut buffer);
        let name = "refuses a changed manifest";
        refused(changed, &signature, Refusal::Signature, name);

        let mut again = |m: &Manifest, refusal, name| {
            let mut buffer = [0; MAX_MANIFEST];
            let bytes = encode(m, &mut buffer);
            refused(bytes, &sign(TEST_KEY, bytes), refusal, name);
        };
        let unknown = Manifest { key: 2, ..good };
        again(&unknown, Refusal::Signature, "refuses an unknown key ID");
        let next = Manifest {
            oldest_bootloader: self.device.bootloader + 1,
            ..good
        };
        let name = "refuses what needs a newer bootloader";
        again(&next, Refusal::Bootloader, name);
        let same = self.manifest(self.image.version);
        again(&same, Refusal::SameVersion, "refuses the same version");
        if self.image.version > [0, 0, 0] {
            let older = self.manifest([0, 0, 0]);
            again(&older, Refusal::OlderVersion, "refuses an older version");
        } else {
            check(
                false,
                "there is an older version. Write this one as 0.0.1 or newer",
            );
        }

        // Writes only ones, which change nothing even if this check is broken. An erase would,
        // so it comes only once the write was refused.
        let own = LAYOUT.slot_region(self.device.running);
        for (name, places) in [
            (
                "refuses to write and erase the running slot",
                [own.start, own.start + SECTOR, own.end - SECTOR],
            ),
            (
                "refuses to write and erase the other parts of flash",
                [BOOTLOADER.start, SETTINGS.start, CRASH_AND_LOGS.start],
            ),
        ] {
            let closed = places.iter().all(|&at| {
                flash.program(at, &[0xFF; 4]) == Err(OUTSIDE)
                    && flash.erase_sector(at) == Err(OUTSIDE)
            });
            check(closed, name);
        }
        let same = self.fingerprint(flash)? == before;
        check(same, "no refusal changed the flash");
        Ok(())
    }

    /// Of all that an update changes first: the slot choice, the progress, and the first and the
    /// last sector of the other slot.
    fn fingerprint(&self, flash: &mut impl Flash<Error = Problem>) -> Outcome<[u8; 32]> {
        let mut hash = Sha256::new();
        let other = self.device.running.other();
        let spare = LAYOUT.slot(other);
        for (start, length) in [
            (SLOT_CHOICE.start, SLOT_CHOICE.size()),
            (UPDATE_PROGRESS.start, UPDATE_PROGRESS.size()),
            (spare, SECTOR),
            (LAYOUT.image_record(other), SECTOR),
        ] {
            auris_boot::hash_flash(flash, start, length, &mut hash).map_err(BootError::Flash)?;
        }
        Ok(hash.finalize().into())
    }

    /// The manifest is right, but one bit near the end of the image is not.
    fn changed_image(&self, flash: &mut impl Flash<Error = Problem>, version: [u16; 3]) -> Outcome {
        // Another build, so that it shares no progress with the update that follows.
        let manifest = Manifest {
            build: "changed",
            ..self.manifest(version)
        };
        let size = self.image.length;
        let mut update = self.begin(flash, &manifest)?;
        self.send(flash, &mut update, size, Some(size - 9))?;
        let result = update.finish(flash);
        check(
            result == Err(Error::WrongImage),
            "refuses a changed byte in the image",
        );
        let other = auris_boot::check_image(flash, &LAYOUT, self.device.running.other())
            .map_err(BootError::Flash)?;
        check(other.is_none(), "the bootloader would not start it either");
        let written = self.begin(flash, &manifest)?.written();
        check(written == 0, "it has to be sent again from the start");
        Ok(())
    }
}
