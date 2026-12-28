//! The self-test after an update, and the security epoch:
//!
//! `scripts/run.sh trial-test 180 "trial tests done"`
//!
//! It copies its running image to the other slot as a newer version, and restarts four times. The
//! first time, the self-test of the new version never passes, so the device goes back after one
//! minute. The second time it passes after 8 seconds, and the lowest accepted epoch goes up.
//!
//! It erases all settings, the slot choice, the progress of updates and the other slot. In the end,
//! both slots hold this program. It does not build for Nano, which has one slot. Signatures are not
//! part of it, see `ota-test`.
#![no_std]
#![no_main]

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use auris::{
    CheckIn, CrashKind, Duration, Priority, Stack, Supervisor, Thread, ThreadCx, crash_record,
    println,
};
use auris_boot::{Error as BootError, Flash, ImageRecord, Region, Slot};
use auris_chip_esp32::{
    FLASH, LAYOUT, SETTINGS,
    console::Console,
    flash::{FlashError, RomFlash, running_slot},
    reset::{self, Reset},
    watchdog,
};
use auris_kernel_esp32::flash::WindowedFlash;
use auris_ota::{
    Boards, Device, Error, MAX_MANIFEST, Manifest, NotReady, Refusal, Signature, Verifier, epoch,
};
use auris_storage::Storage;

const SECTOR: u32 = LAYOUT.sector_size;
const PRODUCT: &str = "trial-test";
const UPDATE_PROGRESS: Region = FLASH
    .update_progress
    .expect("this layout has one slot, so there is no trial");

static STACK: Stack<16384> = Stack::new();
static TEST: Thread = Thread::new("test", Priority::new(5), &STACK, test);
static ALIVE: CheckIn = CheckIn::new("test", Duration::from_millis(20_000));
static SUPERVISOR: Supervisor =
    Supervisor::new(&[&ALIVE]).self_test(&[("counter", || true), ("display", display_works)]);
auris::app!(TEST; supervisor = SUPERVISOR);

static ASKED: AtomicU32 = AtomicU32::new(0);
static DISPLAY_WORKS: AtomicBool = AtomicBool::new(false);
fn display_works() -> bool {
    ASKED.fetch_add(1, Relaxed);
    DISPLAY_WORKS.load(Relaxed)
}

/// What a reset has to leave alone.
#[repr(C)]
struct Kept {
    starts: AtomicU32,
    failed: AtomicU32,
}
#[unsafe(link_section = ".rtc_slow.trial_test")]
static KEPT: Kept = Kept {
    starts: AtomicU32::new(0),
    failed: AtomicU32::new(0),
};

/// Says yes to everything, so it is only for this test.
struct NoSignature;
impl Verifier for NoSignature {
    fn verify(&self, _: u32, _: &[u8], _: &Signature) -> bool {
        true
    }
}

fn check(passed: bool, name: &str) {
    println!("{} {name}", if passed { "pass" } else { "FAIL" });
    if !passed {
        KEPT.failed.store(1, Relaxed);
    }
}

#[derive(Debug)]
#[expect(dead_code, reason = "only printed")]
enum Problem {
    Flash(FlashError),
    Settings(auris_storage::Error<FlashError>),
    Update(Error<FlashError>),
    NoSlot,
}
impl From<FlashError> for Problem {
    fn from(e: FlashError) -> Self {
        Self::Flash(e)
    }
}
impl From<auris_storage::Error<FlashError>> for Problem {
    fn from(e: auris_storage::Error<FlashError>) -> Self {
        Self::Settings(e)
    }
}
impl From<Error<FlashError>> for Problem {
    fn from(e: Error<FlashError>) -> Self {
        Self::Update(e)
    }
}

fn test(cx: ThreadCx) -> ! {
    if reset::reason() == Reset::PowerOn {
        KEPT.starts.store(0, Relaxed);
        KEPT.failed.store(0, Relaxed);
    }
    let start = KEPT.starts.fetch_add(1, Relaxed);
    let goes_on = step(&cx, start).unwrap_or_else(|e| {
        println!("     stopped by {e:?}");
        check(false, "no error");
        false
    });
    if goes_on {
        println!("     restarting");
        Console::flush();
        watchdog::reset()
    }
    println!(
        "trial tests done, {}",
        if KEPT.failed.load(Relaxed) == 0 {
            "all passed"
        } else {
            "FAILED"
        }
    );
    loop {
        wait(&cx, 1000);
    }
}

/// Sleeps for this time, and checks in.
fn wait(cx: &ThreadCx, ms: u64) {
    ALIVE.check_in(cx);
    cx.sleep(Duration::from_millis(ms));
    ALIVE.check_in(cx);
}

/// Does what belongs to this start. Returns whether the test restarts the device now.
fn step(cx: &ThreadCx, start: u32) -> Result<bool, Problem> {
    // SAFETY: every user of flash here goes through a `WindowedFlash`.
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    let flash = &mut flash;
    let running = running_slot().ok_or(Problem::NoSlot)?;
    let image = auris_boot::check_image(flash, &LAYOUT, running)?.ok_or(Problem::NoSlot)?;
    println!(
        "start {start}: slot {running:?}, version {:?}, after {:?}",
        image.version,
        reset::reason()
    );
    // The versions are 0.0.1 and 0.0.2, and so are their epochs.
    let own = u32::from(image.version[2]);
    let on_trial = auris_boot::on_trial(flash, &LAYOUT, running)?;
    let right = match start {
        0 | 2 => (running, own, on_trial) == (Slot::A, 1, false),
        1 | 3 => (running, own, on_trial) == (Slot::B, 2, true),
        4 => (running, own, on_trial) == (Slot::B, 2, false),
        _ => false,
    };
    check(right, "the right version runs");
    if !right {
        return Ok(false);
    }

    if start == 0 {
        for sector in (SETTINGS.start..SETTINGS.end).step_by(SECTOR as usize) {
            flash.erase_sector(sector)?;
        }
    }
    let mut storage = Storage::open(flash, &auris_storage::Layout::new(SETTINGS, SECTOR))?;
    let mut raise = |flash: &mut _| {
        epoch::raise(&mut storage, flash, &LAYOUT, running, PRODUCT, own).map(|l| l.epoch)
    };
    let lowest = raise(flash)?;
    let device = |epoch| Device {
        layout: LAYOUT,
        progress: Some(UPDATE_PROGRESS),
        running,
        product: PRODUCT,
        board_revision: 1,
        epoch,
        bootloader: 0,
        flash_layout: 1,
        verifier: NoSignature,
    };

    match start {
        0 => {
            check(lowest == 1, "a program from the cable sets the epoch");
            wait(cx, 6000);
            check(ASKED.load(Relaxed) == 0, "no self-test without a trial");
            for (reason, name) in [
                (NotReady::Busy, "refuses an update while it is busy"),
                (NotReady::Power, "refuses an update with too little power"),
                (
                    NotReady::OutputActive,
                    "refuses an update with an active output",
                ),
            ] {
                let refused = begin(flash, &device(lowest), &image, 2, || Err(reason));
                let expected = Error::Refused(Refusal::NotReady(reason));
                check(refused.err() == Some(expected), name);
            }
            install(cx, flash, &device(lowest), &image)?;
            Ok(true)
        }
        1 => {
            check(lowest == 1, "the epoch stays during a trial");
            println!("     waiting for the end of the self-test");
            println!("     restarting");
            for _ in 0..7 {
                wait(cx, 10_000);
            }
            check(false, "a self-test that does not pass resets the chip");
            Ok(false)
        }
        2 => {
            let record = crash_record(cx, 0);
            println!("     {record:?}");
            let failed = record.is_some_and(|r| {
                r.kind == CrashKind::SelfTest
                    && r.thread.as_str() == "display"
                    && (59_000_000..62_000_000).contains(&r.uptime_us)
            });
            check(failed, "the record names the failed self-test");
            check(lowest == 1, "the old version has a good epoch");
            install(cx, flash, &device(lowest), &image)?;
            Ok(true)
        }
        3 => {
            wait(cx, 7500);
            let early = auris_boot::is_confirmed(flash, &LAYOUT, running)?;
            check(
                !early && ASKED.load(Relaxed) > 5,
                "waits for the self-test before it confirms",
            );
            DISPLAY_WORKS.store(true, Relaxed);
            wait(cx, 500);
            check(
                auris_boot::is_confirmed(flash, &LAYOUT, running)?,
                "confirms itself after the self-test",
            );
            let lowest = raise(flash)?;
            check(lowest == 2, "raises the epoch after that");
            let old = begin(flash, &device(lowest), &image, 1, || Ok(()));
            check(
                old.err() == Some(Error::Refused(Refusal::OlderEpoch)),
                "refuses an older epoch",
            );
            Ok(true)
        }
        _ => {
            check(lowest == 2, "the epoch is still there after a restart");
            Ok(false)
        }
    }
}

type Outcome<T> = Result<T, Error<FlashError>>;

/// Offers the running image as the next version, with this epoch.
fn begin(
    flash: &mut impl Flash<Error = FlashError>,
    device: &Device<NoSignature>,
    image: &ImageRecord,
    epoch: u32,
    ready: impl FnOnce() -> Result<(), NotReady>,
) -> Outcome<auris_ota::Update> {
    let [major, minor, patch] = image.version;
    let manifest = Manifest {
        product: device.product,
        boards: Boards::new(&[1]).expect("one revision is allowed"),
        target: image.target,
        size: image.length,
        sha256: image.sha256,
        version: [major, minor, patch + 1],
        epoch,
        oldest_bootloader: 0,
        settings: 1,
        flash_layout: 1,
        release: 1,
        build: "copy",
        key: 1,
    };
    let mut buffer = [0; MAX_MANIFEST];
    let bytes = manifest.encode(&mut buffer).expect("the texts are allowed");
    device.begin(flash, bytes, &[0; 64], |_| ready())
}

fn install(
    cx: &ThreadCx,
    flash: &mut impl Flash<Error = FlashError>,
    device: &Device<NoSignature>,
    image: &ImageRecord,
) -> Outcome<()> {
    let mut update = begin(flash, device, image, 2, || Ok(()))?;
    let from = LAYOUT.slot(device.running);
    let mut part = [0; 1024];
    while update.written() < image.length {
        ALIVE.check_in(cx);
        let at = update.written();
        let part = &mut part[..1024.min((image.length - at) as usize)];
        flash.read(from + at, part).map_err(BootError::Flash)?;
        update.write(flash, at, part)?;
    }
    let result = update.finish(flash);
    check(result.is_ok(), "the next version is in the other slot");
    result
}
