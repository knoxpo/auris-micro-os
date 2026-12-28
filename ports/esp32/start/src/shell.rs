//! Commands on the running device, over the serial line, beside the text that the program prints.

use auris_boot::{Flash, IMAGE_RECORD_LEN, ImageRecord};
use auris_chip_esp32::{
    LAYOUT,
    console::Console,
    flash::{RomFlash, running_slot},
};
use auris_kernel::{Duration, MAX_THREADS, ThreadCx, current_index, info};
use auris_kernel_esp32::flash::WindowedFlash;
use auris_link::Input;
use auris_shell::{Activity, BUFFER, Device, Shell, State, Thread};

use crate::cable::Cable;

/// The stack that the thread of [`over_cable`] needs.
pub const STACK: usize = 4 * 1024;

/// Who the shell belongs to. There are no keys yet, so it is open to whoever has the cable, and
/// `auris ota sign` refuses the program.
pub struct Access {
    /// 1 to 32 visible ASCII characters. The prompt shows it.
    pub product: &'static str,
}

/// How long the send buffer needs for a quarter of its bytes.
const PAUSE: Duration = Duration::from_millis(3);

/// Answers commands that come over the cable, from a program on the computer or from a person at a
/// serial terminal, who presses Enter first. Before that, it prints nothing.
///
/// The commands are `help`, `threads` and `version`.
///
/// The thread takes all serial input, so nothing else can read it. If another thread has it already, this
/// one says so and ends. For a program that takes updates too, there is `update::with_shell`.
pub fn over_cable(cx: ThreadCx, access: &Access) -> ! {
    let Some(mut cable) = Cable::<BUFFER>::take(&cx) else {
        cx.exit()
    };
    let mut shell = Shell::new(access.product);
    loop {
        cable.read(&cx, |input| {
            take(&mut shell, &cx, &input);
            true
        });
        cable.rest(&cx);
    }
}

/// Gives the shell the next input, and sends what it answers.
#[inline(never)]
pub(crate) fn take(shell: &mut Shell, cx: &ThreadCx, input: &Input) {
    shell.take(input, &mut Chip(cx), &mut |bytes| send(cx, bytes));
}

/// Nothing that another thread prints gets into the middle of these bytes.
fn send(cx: &ThreadCx, bytes: &[u8]) {
    // The buffer needs 11 ms to run empty. Less urgent threads can use that time.
    for _ in 0..6 {
        if Console::send_together(bytes) {
            return;
        }
        cx.sleep(PAUSE);
    }
    // One of them prints without a pause, and fills the buffer again each time.
    while !Console::send_together(bytes) {}
}

struct Chip<'a>(&'a ThreadCx);

impl Device for Chip<'_> {
    fn version(&mut self) -> Option<([u16; 3], State)> {
        let slot = running_slot()?;
        // SAFETY: every other user of flash goes through a `WindowedFlash` too.
        let mut flash = WindowedFlash::new(self.0, unsafe { RomFlash::new() });
        let mut record = [0; IMAGE_RECORD_LEN];
        flash.read(LAYOUT.image_record(slot), &mut record).ok()?;
        let image = ImageRecord::from_bytes(&record)?;
        let state = match auris_boot::on_trial(&mut flash, &LAYOUT, slot) {
            Ok(true) => State::OnTrial,
            Ok(false) => State::Confirmed,
            Err(_) => State::Unknown,
        };
        Some((image.version, state))
    }

    fn threads(&mut self, each: &mut dyn FnMut(usize, Thread)) {
        for number in 0..MAX_THREADS {
            let Some(thread) = info(number) else {
                continue;
            };
            let activity = if current_index() == Some(number) {
                Activity::Running
            } else if thread.blocked {
                Activity::Waiting
            } else {
                Activity::Ready
            };
            each(
                number,
                Thread {
                    name: thread.name,
                    priority: thread.priority.level(),
                    activity,
                    stack_used: thread.stack_used,
                    stack_size: thread.stack_size,
                },
            );
        }
    }
}
