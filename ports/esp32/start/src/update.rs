//! Takes signed updates over the serial line, beside the text that the program prints.

use auris_boot::Slot;
use auris_chip_esp32::{
    FLASH, LAYOUT, SETTINGS,
    console::Console,
    flash::{RomFlash, running_slot},
    image, watchdog,
};
use auris_kernel::{Duration, Instant, ThreadCx};
use auris_kernel_esp32::flash::WindowedFlash;
use auris_link::Input;
use auris_ota::{Device, Keys, epoch};
pub use auris_ota::{NotReady, PUBLIC_KEY_LEN, epoch::Epoch};
use auris_ota_link::{BUFFER, Service};
use auris_runtime_esp32::println;

use crate::cable::Cable;

const _: () = assert!(
    LAYOUT.slot_b.is_some(),
    "Nano has one slot, so a program there cannot update itself"
);

/// The stack that the thread of [`over_cable`] needs. The signature check takes most of it.
pub const STACK: usize = 16 * 1024;

/// What a release has to be made for. `auris ota sign` writes the same into it, and reads the epoch
/// from the program.
pub struct Product {
    /// 1 to 32 visible ASCII characters.
    pub name: &'static str,
    pub board_revision: u16,
    /// Goes up with a release that fixes a security problem. Once this version is confirmed, the device
    /// keeps the number in its settings, and takes no release with a lower one any more.
    pub epoch: Epoch,
    /// Who may sign, each with the ID that the key was made with.
    pub keys: &'static [(u32, [u8; PUBLIC_KEY_LEN])],
}

/// Changes when parts of flash move within a profile.
const FLASH_LAYOUT: u32 = 1;

const PAUSE: Duration = Duration::from_millis(2);
/// Before the reply to a signature check, which takes 0.16 s. So a flood of offers gets a small part
/// of the time, and less urgent threads the rest.
const AFTER_CHECK: Duration = Duration::from_millis(1000);
/// So that the last reply gets out, and can be asked for once more.
const BEFORE_RESTART: Duration = Duration::from_millis(1500);
/// How often a version on trial looks whether it was confirmed.
const LOOK_AGAIN: Duration = Duration::from_millis(1000);

/// Waits for `auris ota install` on the other end of the cable, and restarts the device with the new
/// version. That one has to run for five seconds, or pass its self-test if the program has a
/// supervisor. Otherwise the old one comes back.
///
/// `ready` says whether the device may update now. It is asked before each part is written, so it has
/// to be quick, and again before the restart. Both wait until it agrees.
///
/// The thread takes all serial input, so nothing else can read it. If another thread has it already, this
/// one says so and ends. A thread that is more urgent and works for longer than 80 ms without a pause makes
/// it miss some. Then the transfer takes longer.
pub fn over_cable(cx: ThreadCx, product: &Product, ready: fn() -> Result<(), NotReady>) -> ! {
    run(cx, product, ready, |_, _| ())
}

/// The same with the shell beside it, in this one thread. The stack is [`STACK`] too.
#[cfg(feature = "shell")]
pub fn with_shell(
    cx: ThreadCx,
    product: &Product,
    ready: fn() -> Result<(), NotReady>,
    access: &crate::shell::Access,
) -> ! {
    let mut shell = auris_shell::Shell::new(access.product);
    #[cfg(feature = "clock")]
    let mut asks = crate::clock::Asks::new();
    run(cx, product, ready, |cx, input| {
        let Some(input) = input else {
            #[cfg(feature = "clock")]
            asks.turn(cx);
            return;
        };
        #[cfg(feature = "clock")]
        asks.take(cx, input);
        crate::shell::take(&mut shell, cx, input);
    })
}

/// `beside` gets everything that arrives, also the requests of updates. In between, it gets nothing.
fn run(
    cx: ThreadCx,
    product: &Product,
    ready: fn() -> Result<(), NotReady>,
    mut beside: impl FnMut(&ThreadCx, Option<&Input>),
) -> ! {
    let Some(running) = running_slot() else {
        println!("this program runs from no slot, so it takes no updates");
        cx.exit()
    };
    let Some(mut cable) = Cable::<BUFFER>::take(&cx) else {
        cx.exit()
    };
    // The whole product has to stay in the image, or `auris ota sign` would not find its epoch.
    let product = core::hint::black_box(product);
    let own = product.epoch.number();
    // SAFETY: every other user of flash goes through a `WindowedFlash` too.
    let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
    // Less urgent threads run between two sectors, so that a supervisor hears from them.
    let pause = || cx.sleep(PAUSE);
    let stored = lowest_epoch(&mut flash, running, product, pause);
    let mut to_raise = stored < own;
    let mut looked = cx.now();
    let mut device = Device {
        layout: LAYOUT,
        progress: FLASH.update_progress,
        running,
        product: product.name,
        board_revision: product.board_revision,
        // While this version is on trial, it takes no release at all. So its own number may count
        // already, and there is no gap right after the confirmation.
        epoch: stored.max(own),
        // One that cannot be read counts as old, so what needs a newer one is refused.
        bootloader: image::bootloader_number(&mut flash).unwrap_or(0),
        flash_layout: FLASH_LAYOUT,
        verifier: Keys(product.keys),
    };
    let mut service = Service::new();
    let mut selected: Option<Instant> = None;
    loop {
        beside(&cx, None);
        // After each request, the restart and less urgent threads get their turn.
        cable.read(&cx, |input| {
            beside(&cx, Some(&input));
            let Input::Frame(frame) = input else {
                return true;
            };
            let mut asked = false;
            let send = |reply: &[u8], checked| {
                asked = true;
                if checked {
                    cx.sleep(AFTER_CHECK);
                }
                // At most 5 ms. With a sleep, a thread that always prints would fill the room again.
                while !Console::send_together(reply) {}
            };
            service.take(&frame, &device, &mut flash, pause, ready, send);
            #[cfg(feature = "sleep")]
            if asked {
                crate::sleep::note_update();
            }
            !asked
        });
        #[cfg(feature = "sleep")]
        if service.is_selected() {
            crate::sleep::note_update();
        }
        if !service.is_selected() {
            selected = None;
        } else if cx.now() - *selected.get_or_insert(cx.now()) > BEFORE_RESTART && ready().is_ok() {
            println!("restarting with the new version");
            #[cfg(feature = "clock")]
            crate::clock::last_save(None);
            Console::flush();
            watchdog::reset()
        }
        if to_raise && cx.now() - looked > LOOK_AGAIN {
            looked = cx.now();
            if auris_boot::is_confirmed(&mut flash, &LAYOUT, running).unwrap_or(false) {
                device.epoch = lowest_epoch(&mut flash, running, product, pause).max(own);
                to_raise = false;
            }
        }
        cable.rest(&cx);
    }
}

/// The number that the device keeps, after this version has raised it if it may. If the settings do not
/// work, only the number of this program counts, so that the device can still get a repaired one.
///
/// It opens the store anew each time, and only the part with the settings. Nothing else in the `auris`
/// package uses that yet.
#[inline(never)]
fn lowest_epoch(
    flash: &mut WindowedFlash,
    running: Slot,
    product: &Product,
    pause: impl FnMut(),
) -> u32 {
    let (name, own) = (product.name, product.epoch.number());
    match epoch::raise_in(flash, SETTINGS, &LAYOUT, running, name, own, pause) {
        Ok(lowest) => {
            if lowest.lost {
                println!(
                    "the settings were empty or damaged, so they name no older security epoch"
                );
            }
            lowest.epoch
        }
        Err(e) => {
            println!("the settings do not keep the security epoch: {e:?}");
            0
        }
    }
}
