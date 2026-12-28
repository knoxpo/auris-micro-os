//! Commands on the running device, over the serial line, beside the text that the program prints.

use core::cell::Cell;

use auris_boot::{Flash, IMAGE_RECORD_LEN, ImageRecord};
use auris_chip_esp32::{
    LAYOUT,
    console::Console,
    flash::{RomFlash, running_slot},
    watchdog,
};
use auris_crash::Record;
use auris_kernel::{Duration, MAX_THREADS, Priority, ThreadCx, current_index, find, info};
use auris_kernel_esp32::{crash, flash::WindowedFlash};
use auris_link::Input;
use auris_shell::{Activity, BUFFER, Device, NotChanged, Shell, State, Thread, latest_before};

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
/// The commands are `crashes`, `help`, `power`, `priority`, `restart`, `threads`, `uptime` and `version`.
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
    let stopped = Cell::new(false);
    let mut chip = Chip {
        cx,
        stopped: &stopped,
    };
    shell.take(input, &mut chip, &mut |bytes| {
        if stopped.get() {
            // No thread runs any more, so none can fill the buffer again, and a sleep would never end.
            while !Console::send_together(bytes) {}
        } else {
            send(cx, bytes);
        }
    });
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

struct Chip<'a> {
    cx: &'a ThreadCx,
    /// Set right before the restart.
    stopped: &'a Cell<bool>,
}

impl Device for Chip<'_> {
    fn version(&mut self) -> Option<([u16; 3], State)> {
        let slot = running_slot()?;
        // SAFETY: every other user of flash goes through a `WindowedFlash` too.
        let mut flash = WindowedFlash::new(self.cx, unsafe { RomFlash::new() });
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

    fn uptime(&mut self) -> u64 {
        self.cx.now().as_micros()
    }

    fn crash(&mut self, before: u32) -> Option<Record> {
        // SAFETY: every other user of flash goes through a `WindowedFlash` too.
        let mut flash = WindowedFlash::new(self.cx, unsafe { RomFlash::new() });
        latest_before(&crash::AREA, &mut flash, before).unwrap_or(None)
    }

    fn set_priority(&mut self, thread: u8, level: u8) -> Result<&'static str, NotChanged> {
        let number = usize::from(thread);
        let name = info(number).ok_or(NotChanged::NoThread)?.name;
        // Only those that the program names. All others belong to the system: idle, the supervisor or the end
        // of the trial, and the radio.
        // SAFETY: `app!` defines it with this type.
        let own = unsafe { crate::AURIS_APP_THREADS };
        let id = find(own, number).ok_or(NotChanged::System)?;
        id.set_priority(self.cx, Priority::new(level));
        Ok(name)
    }

    fn stop(&mut self) {
        crash::stop_for_restart();
        self.stopped.set(true);
    }

    fn restart(&mut self) {
        Console::flush();
        watchdog::reset()
    }

    #[cfg(feature = "sleep")]
    fn sleep(&mut self) -> Option<auris_shell::Sleep> {
        use auris_shell::Sleep;
        #[cfg(feature = "light-sleep")]
        if crate::sleep::settings().light {
            let asleep = crate::light::asleep();
            return Some(Sleep::Light {
                times: asleep.times,
                by_pins: asleep.by_pins,
                slept: asleep.slept,
                latest: asleep.latest,
                margin: asleep.margin.micros() as u32,
                broken: asleep.broken,
            });
        }
        Some(Sleep::Deep {
            every: crate::sleep::settings().wake_every,
            woken: crate::sleep::woken(),
        })
    }

    #[cfg(feature = "sleep")]
    fn locks(&mut self, each: &mut dyn FnMut(&str, u32, u32)) {
        crate::sleep::locks(each);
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
