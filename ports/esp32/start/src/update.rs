//! Takes signed updates over the serial line, beside the text that the program prints.

use auris_chip_esp32::{
    FLASH, LAYOUT,
    console::Console,
    flash::{RomFlash, running_slot},
    image,
    interrupt::Source,
    serial, watchdog,
};
use auris_kernel::{Duration, Instant, ThreadCx};
use auris_kernel_esp32::flash::WindowedFlash;
use auris_ota::{Device, Keys};
pub use auris_ota::{NotReady, PUBLIC_KEY_LEN};
use auris_ota_link::Service;
use auris_runtime_esp32::{
    interrupt::{Level, connect},
    println,
};

const _: () = assert!(
    LAYOUT.slot_b.is_some(),
    "Nano has one slot, so a program there cannot update itself"
);

/// The stack that the thread of [`over_cable`] needs. The signature check takes most of it.
pub const STACK: usize = 16 * 1024;

/// What a release has to be made for. `auris ota sign` writes the same into it.
pub struct Product {
    /// 1 to 32 visible ASCII characters.
    pub name: &'static str,
    pub board_revision: u16,
    /// No release with a lower one is taken.
    pub epoch: u32,
    /// Who may sign, each with the ID that the key was made with.
    pub keys: &'static [(u32, [u8; PUBLIC_KEY_LEN])],
}

/// Changes when parts of flash move within a profile.
const FLASH_LAYOUT: u32 = 1;

/// While a request arrives. The buffer of the serial line lasts for 89 ms.
const BUSY: Duration = Duration::from_millis(3);
const IDLE: Duration = Duration::from_millis(40);
/// Without any input for this long, nobody is sending.
const QUIET: Duration = Duration::from_millis(1000);
/// Before the reply to a signature check, which takes 0.16 s. So a flood of offers gets a small part
/// of the time, and less urgent threads the rest.
const AFTER_CHECK: Duration = Duration::from_millis(1000);
/// So that the last reply gets out, and can be asked for once more.
const BEFORE_RESTART: Duration = Duration::from_millis(1500);

/// Waits for `auris ota install` on the other end of the cable, and restarts the device with the new
/// version. That one has to run for five seconds, or the old one comes back.
///
/// `ready` says whether the device may update now. It is asked before each part is written, so it has
/// to be quick, and again before the restart. Both wait until it agrees.
///
/// The thread takes all serial input, so nothing else can read it. A thread that is more urgent and
/// works for longer than 80 ms without a pause makes it miss some. Then the transfer takes longer.
pub fn over_cable(cx: ThreadCx, product: &Product, ready: fn() -> Result<(), NotReady>) -> ! {
    let Some(running) = running_slot() else {
        println!("this program runs from no slot, so it takes no updates");
        cx.exit()
    };
    // SAFETY: every other user of flash goes through a `WindowedFlash` too.
    let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
    let device = Device {
        layout: LAYOUT,
        progress: FLASH.update_progress,
        running,
        product: product.name,
        board_revision: product.board_revision,
        epoch: product.epoch,
        // One that cannot be read counts as old, so what needs a newer one is refused.
        bootloader: image::bootloader_number(&mut flash).unwrap_or(0),
        flash_layout: FLASH_LAYOUT,
        verifier: Keys(product.keys),
    };
    connect(Source::SERIAL, Level::Two, serial::on_interrupt);
    serial::start();

    let mut service = Service::new();
    let mut last_input = cx.now();
    let mut selected: Option<Instant> = None;
    loop {
        let mut asked = false;
        // After each request, the restart and less urgent threads get their turn.
        while !asked && let Some(byte) = serial::read() {
            last_input = cx.now();
            // Lets less urgent threads run between two sectors.
            let pause = || cx.sleep(Duration::from_millis(2));
            let send = |reply: &[u8], checked| {
                asked = true;
                if checked {
                    cx.sleep(AFTER_CHECK);
                }
                // At most 5 ms. With a sleep, a thread that always prints would fill the room again.
                while !Console::send_together(reply) {}
            };
            service.take(byte, &device, &mut flash, pause, ready, send);
        }
        if !service.is_selected() {
            selected = None;
        } else if cx.now() - *selected.get_or_insert(cx.now()) > BEFORE_RESTART && ready().is_ok() {
            println!("restarting with the new version");
            Console::flush();
            watchdog::reset()
        }
        let quiet = cx.now() - last_input > QUIET;
        cx.sleep(if quiet { IDLE } else { BUSY });
    }
}
