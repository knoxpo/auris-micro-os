//! Stores settings and pairing keys, restarts the chip, and looks for them again.
//!
//! It erases the 64 KiB for settings from 0x1E0000, and nothing else. What to check after a
//! restart is itself a setting. Cutting the power is not part of it: a restart of the chip
//! leaves its flash in peace.
#![no_std]
#![no_main]

use core::panic::PanicInfo;

use auris_boot::Flash;
use auris_chip_esp32::{
    STORAGE_START,
    console::Console,
    flash::{FlashError, RomFlash},
    reset::{self, Reset},
    watchdog,
};
use auris_kernel::*;
use auris_kernel_esp32::{crash, flash::WindowedFlash};
use auris_runtime_esp32::println;
use auris_storage::{Error, Key, Kind, Layout, MAX_VALUE, Owner, Storage};

auris_runtime_esp32::entry!(main);

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    crash::on_panic(info)
}

const SECTOR: u32 = 0x1000;
const SECTORS: u32 = 16;
const LAYOUT: Layout = Layout::new(STORAGE_START, SECTOR);

/// The test itself. Its settings say how far it is, and which checks failed.
const TEST: Owner = Owner::new(1, 1);
const STEP: Key = Key::setting(TEST, 1, 1);
const FAILURES: Key = Key::setting(TEST, 2, 1);

/// Stands for an application whose second version keeps its settings in another way.
const APP: Owner = Owner::new(2, 1);
const APP_2: Owner = Owner::new(2, 2);
const NAME: Key = Key::setting(APP, 1, 32);
const LONG: Key = Key::setting(APP, 2, MAX_VALUE);
const COUNTER: Key = Key::setting(APP, 3, 4);
const COUNTER_2: Key = Key::setting(APP_2, 3, 8);
const SECRET: Key = Key::pairing(APP, 1, 32);

const SECRET_VALUE: [u8; 32] = *b"this is a secret of the test....";
/// A bank for settings holds about 700 of them.
const CHANGES: u32 = 2000;

type Outcome<T = ()> = Result<T, Error<FlashError>>;

static STACK: Stack<8192> = Stack::new();
static THREAD: Thread = Thread::new("storage", Priority::new(5), &STACK, run);

fn main() -> ! {
    // Each start has this long. A hang then shows as the wrong reason of the next start.
    watchdog::start(60);
    static THREADS: [&Thread; 1] = [&THREAD];
    start(&THREADS)
}

fn run(cx: ThreadCx) -> ! {
    // SAFETY: nothing else uses flash commands, and the windows mask the interrupts.
    let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
    let result = step(&cx, &mut flash);
    let used = (0..MAX_THREADS)
        .filter_map(info)
        .find(|thread| thread.name == "storage")
        .map_or(0, |thread| thread.stack_used);
    println!("     {used} bytes of stack used, with those of this test");
    match result {
        Ok(None) => {
            println!("     restarting");
            Console::flush();
            watchdog::reset()
        }
        Ok(Some(failures)) => {
            let all = if failures == 0 {
                "all passed"
            } else {
                "FAILED"
            };
            println!("storage tests done, {all}");
        }
        Err(e) => println!("FAIL {e:?}\nstorage tests done, FAILED"),
    }
    watchdog::stop();
    loop {
        cx.sleep(Duration::from_millis(1000));
    }
}

/// Does what is next. Returns the number of failures after the last step.
fn step(cx: &ThreadCx, flash: &mut WindowedFlash) -> Outcome<Option<u8>> {
    let mut failures = 0;
    let mut report = |name: &str, passed: bool| {
        println!("{} {name}", if passed { "pass" } else { "FAIL" });
        failures += u8::from(!passed);
    };

    let reason = reset::reason();
    if reason == Reset::PowerOn {
        println!("first start, erasing the settings");
        for sector in 0..SECTORS {
            flash.erase_sector(STORAGE_START + sector * SECTOR)?;
        }
    }
    let began = cx.now();
    let mut storage = Storage::open(flash, &LAYOUT)?;
    println!("     open {} us", (cx.now() - began).as_micros());

    let mut one = [0];
    let step = match storage.get(flash, &STEP, &mut one)? {
        Some(&[step]) => step,
        _ => 0,
    };
    if step > 0 {
        report("the chip restarted itself", reason == Reset::Software);
        report(
            "nothing was lost or damaged",
            [Kind::Setting, Kind::Pairing]
                .iter()
                .all(|&kind| !storage.was_empty(kind) && !storage.was_damaged(kind)),
        );
    } else {
        report(
            "the erased region is new",
            storage.was_empty(Kind::Setting) && storage.was_empty(Kind::Pairing),
        );
    }

    let mut buf = [0; MAX_VALUE];
    let mut long = [0; MAX_VALUE];
    for (n, byte) in long.iter_mut().enumerate() {
        *byte = (n * 7) as u8;
    }
    match step {
        0 => {
            storage.set(flash, &NAME, b"kitchen")?;
            storage.set(flash, &LONG, &long)?;
            storage.set(flash, &COUNTER, &0u32.to_le_bytes())?;
            storage.set(flash, &SECRET, &SECRET_VALUE)?;
            report("the secret is in flash", holds(flash, &SECRET_VALUE)?);
        }
        1 => {
            let name = storage.get(flash, &NAME, &mut buf)?;
            report("a short value", name == Some(b"kitchen"));
            let value = storage.get(flash, &LONG, &mut buf)?;
            report("the longest value", value == Some(&long));
            let secret = storage.get(flash, &SECRET, &mut buf)?;
            report("a pairing key", secret == Some(&SECRET_VALUE));

            storage.remove(flash, &NAME)?;
            let (mut longest, began) = (Duration::from_millis(0), cx.now());
            for n in 1..=CHANGES {
                let before = cx.now();
                storage.set(flash, &COUNTER, &n.to_le_bytes())?;
                longest = longest.max(cx.now() - before);
            }
            println!(
                "     {CHANGES} changes, {} us each, the longest {} us",
                (cx.now() - began).as_micros() / u64::from(CHANGES),
                longest.as_micros()
            );
        }
        2 => {
            let counter = storage.get(flash, &COUNTER, &mut buf)?;
            report("the last change", counter == Some(&CHANGES.to_le_bytes()));
            let name = storage.get(flash, &NAME, &mut buf)?;
            report("a removed value stays removed", name.is_none());
            let value = storage.get(flash, &LONG, &mut buf)?;
            report("a value that moved", value == Some(&long));

            storage.clear(flash, Kind::Pairing)?;
            report("a cleared secret is erased", !holds(flash, &SECRET_VALUE)?);
            storage.migrate(flash, Kind::Setting, APP, APP_2, |m| {
                let mut old = [0; 4];
                match m.get(&COUNTER, &mut old)? {
                    Some(_) => m.set(
                        &COUNTER_2,
                        &u64::from(u32::from_le_bytes(old)).to_le_bytes(),
                    ),
                    None => Ok(()),
                }
            })?;
        }
        _ => {
            let secret = storage.get(flash, &SECRET, &mut buf)?;
            report("a cleared pairing key stays away", secret.is_none());
            let counter = storage.get(flash, &COUNTER_2, &mut buf)?;
            report(
                "a migrated value",
                counter == Some(&u64::from(CHANGES).to_le_bytes()),
            );
            let old = storage.get(flash, &COUNTER, &mut buf);
            report(
                "the old version is refused",
                old == Err(Error::OtherVersion(2)),
            );
        }
    }

    let before = storage.get(flash, &FAILURES, &mut one)?;
    let failures = failures.saturating_add(before.map_or(0, |b| b[0]));
    storage.set(flash, &FAILURES, &[failures])?;
    storage.set(flash, &STEP, &[step + 1])?;
    Ok((step >= 3).then_some(failures))
}

/// Whether these bytes are anywhere in the region.
fn holds(flash: &mut WindowedFlash, wanted: &[u8; 32]) -> Outcome<bool> {
    let mut chunk = [0; 256];
    let end = STORAGE_START + SECTORS * SECTOR;
    // The last bytes of a chunk are read again with the next one.
    for at in (STORAGE_START..end - 32).step_by(256 - 32) {
        let chunk = &mut chunk[..256.min(end - at) as usize];
        flash.read(at, chunk)?;
        if chunk.windows(32).any(|part| part == wanted) {
            return Ok(true);
        }
    }
    Ok(false)
}
