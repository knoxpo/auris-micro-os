//! What answers: an open shell, or one that runs only what is signed.

use core::cell::Cell;

use auris_boot::{Flash, IMAGE_RECORD_LEN, ImageRecord, Slot};
use auris_chip_esp32::{
    FLASH, LAYOUT,
    console::Console,
    flash::{RomFlash, running_slot},
    reset::{self, Reset},
    watchdog,
};
use auris_crash::Record;
use auris_kernel::{Duration, MAX_THREADS, Priority, ThreadCx, current_index, find, info};
use auris_kernel_esp32::{crash, flash::WindowedFlash};
use auris_link::Input;
use auris_shell::{
    Activity, Commands, Device, NotChanged, PUBLIC_KEY_LEN, State, Thread, latest_before,
    tree::Facts,
};

use super::Access;
use crate::cable::Cable;

/// How long the send buffer needs for a quarter of its bytes.
const PAUSE: Duration = Duration::from_millis(3);

/// `auris` refuses a release with a shell that has no key. This says so to it.
#[inline(always)]
pub fn look_for_keys(access: &Access) {
    if cfg!(feature = "shell-signed") && !access.has_keys() {
        auris_shell::leave_without_key();
    }
}

/// Never returns.
pub fn answer(cx: ThreadCx, access: &Access, commands: &'static Commands) -> ! {
    let Some(mut cable) = Cable::<{ kind::BUFFER }>::take(&cx) else {
        cx.exit()
    };
    let mut shell = Running::new(access, &[], commands);
    loop {
        #[cfg(feature = "clock")]
        shell.turn(&cx);
        cable.read(&cx, |input| {
            shell.take(&cx, &input);
            true
        });
        cable.rest(&cx);
    }
}

/// The shell that this build has.
pub use kind::Running;

#[cfg(not(feature = "shell-signed"))]
mod kind {
    use super::*;
    pub use auris_shell::BUFFER;
    use auris_shell::Shell;

    pub struct Running {
        shell: Shell,
        #[cfg(feature = "clock")]
        asks: crate::clock::Asks,
    }

    impl Running {
        pub fn new(
            access: &Access,
            _: &[(u32, [u8; PUBLIC_KEY_LEN])],
            commands: &'static Commands,
        ) -> Self {
            Self {
                shell: Shell::new(access.product(), commands),
                #[cfg(feature = "clock")]
                asks: crate::clock::Asks::new(),
            }
        }

        /// Each time that nothing has come.
        #[cfg(feature = "clock")]
        pub fn turn(&mut self, cx: &ThreadCx) {
            self.asks.turn(cx);
        }

        /// Gives the shell the next input, and sends what it answers.
        #[inline(never)]
        pub fn take(&mut self, cx: &ThreadCx, input: &Input) {
            #[cfg(feature = "clock")]
            self.asks.take(cx, input);
            #[cfg(feature = "sleep")]
            let _awake = crate::sleep::command();
            let stopped = Cell::new(false);
            let mut chip = Chip {
                cx,
                stopped: &stopped,
            };
            self.shell
                .take(input, cx, &mut chip, &mut |bytes| send(cx, &stopped, bytes));
            #[cfg(feature = "sleep")]
            crate::sleep::note_cable();
        }
    }
}

#[cfg(feature = "shell-signed")]
mod kind {
    use super::*;
    use auris_chip_esp32::efuse;
    use auris_kernel_esp32::adc::random;
    pub use auris_shell::SIGNED_BUFFER as BUFFER;
    use auris_shell::{ADDRESS_LEN, Groups, Guard, RANDOM_LEN, SIGNATURE_LEN, SignedShell};
    use auris_signature::PublicKey;

    const _: () = assert!(PUBLIC_KEY_LEN == auris_signature::PUBLIC_KEY_LEN);

    /// After a wrong signature. The check takes 0.16 s, so a flood of them gets a small part of the time, and
    /// less urgent threads the rest.
    const AFTER_WRONG: Duration = Duration::from_millis(1000);

    type Keys = [(u32, [u8; PUBLIC_KEY_LEN])];

    pub struct Running<'a> {
        shell: SignedShell,
        access: &'a Access,
        /// Those for updates. They open no shell.
        others: &'a Keys,
        /// When the last random bytes were made, in microseconds since the start.
        #[cfg(feature = "clock")]
        random: u64,
    }

    impl<'a> Running<'a> {
        pub fn new(access: &'a Access, others: &'a Keys, commands: &'static Commands) -> Self {
            let groups = match (cfg!(feature = "shell-control"), cfg!(feature = "clock")) {
                (false, false) => Groups::LOOK,
                (true, false) => Groups::LOOK_AND_CONTROL,
                (false, true) => Groups::LOOK_AND_TIME,
                (true, true) => Groups::ALL,
            };
            Self {
                shell: SignedShell::new(access.product(), groups, commands),
                access,
                others,
                #[cfg(feature = "clock")]
                random: 0,
            }
        }

        /// Only the command `time` sets the time, with a signature. So this asks nobody for it. `auris ota sign` refuses a
        /// program that does.
        #[cfg(feature = "clock")]
        pub fn turn(&mut self, _: &ThreadCx) {}

        /// Gives the shell the next input, and sends what it answers.
        #[inline(never)]
        pub fn take(&mut self, cx: &ThreadCx, input: &Input) {
            #[cfg(feature = "sleep")]
            let _awake = crate::sleep::command();
            let stopped = Cell::new(false);
            let mut chip = Locked {
                chip: Chip {
                    cx,
                    stopped: &stopped,
                },
                access: self.access,
                others: self.others,
                #[cfg(feature = "clock")]
                random: &mut self.random,
                #[cfg(feature = "clock")]
                arrived: cx.now().as_micros(),
            };
            self.shell
                .take(input, cx, &mut chip, &mut |bytes| send(cx, &stopped, bytes));
            #[cfg(feature = "sleep")]
            crate::sleep::note_cable();
        }
    }

    struct Locked<'a> {
        chip: Chip<'a>,
        access: &'a Access,
        others: &'a Keys,
        #[cfg(feature = "clock")]
        random: &'a mut u64,
        /// When this input came, before the check of its signature.
        #[cfg(feature = "clock")]
        arrived: u64,
    }

    impl Guard for Locked<'_> {
        fn random(&mut self) -> Option<[u8; RANDOM_LEN]> {
            // Before they are there, so that nothing is signed earlier than this.
            #[cfg(feature = "clock")]
            {
                *self.random = self.chip.cx.now().as_micros();
            }
            let mut bytes = [0; RANDOM_LEN];
            random(self.chip.cx, &mut bytes).ok()?;
            Some(bytes)
        }

        fn address(&mut self) -> [u8; ADDRESS_LEN] {
            // A chip whose address is damaged still has its random bytes, which are only for this session.
            efuse::address().map_or([0; ADDRESS_LEN], |address| address.0)
        }

        // The check needs more stack than all the rest.
        #[inline(never)]
        fn is_signed(&mut self, id: u32, message: &[u8], signature: &[u8; SIGNATURE_LEN]) -> bool {
            self.access
                .key(id, self.others)
                .and_then(PublicKey::from_bytes)
                .is_some_and(|key| key.signed(message, signature))
        }

        fn rest(&mut self) {
            self.chip.cx.sleep(AFTER_WRONG);
        }
    }

    impl Device for Locked<'_> {
        fn version(&mut self) -> Option<([u16; 3], State)> {
            self.chip.version()
        }

        fn uptime(&mut self) -> u64 {
            self.chip.uptime()
        }

        fn threads(&mut self, each: &mut dyn FnMut(usize, Thread)) {
            self.chip.threads(each);
        }

        fn crash(&mut self, before: u32) -> Option<Record> {
            self.chip.crash(before)
        }

        fn set_priority(&mut self, thread: u8, level: u8) -> Result<&'static str, NotChanged> {
            self.chip.set_priority(thread, level)
        }

        fn stop(&mut self) {
            self.chip.stop();
        }

        fn restart(&mut self) {
            self.chip.restart();
        }

        fn power(&mut self, out: &mut dyn core::fmt::Write) -> core::fmt::Result {
            self.chip.power(out)
        }

        #[cfg(feature = "clock")]
        fn set_time(&mut self, millis: u64, out: &mut dyn core::fmt::Write) -> auris_shell::Result {
            crate::clock::signed(millis, *self.random, self.arrived, out)
        }
    }
}

/// Nothing that another thread prints gets into the middle of these bytes.
// Otherwise, each place that sends something gets a copy, which are 1 KB.
#[inline(never)]
fn send(cx: &ThreadCx, stopped: &Cell<bool>, bytes: &[u8]) {
    // The buffer needs 11 ms to run empty. Less urgent threads can use that time. Once they have stopped,
    // none can fill the buffer again, and a sleep would never end.
    for _ in 0..6 {
        if stopped.get() {
            break;
        }
        if Console::send_together(bytes) {
            return;
        }
        cx.sleep(PAUSE);
    }
    // One of them prints without a pause, and fills the buffer again each time.
    while !Console::send_together(bytes) {}
}

pub fn with_facts(cx: &ThreadCx, work: &mut dyn FnMut(&mut dyn Facts)) {
    work(&mut Chip {
        cx,
        stopped: &Cell::new(false),
    });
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
        #[cfg(feature = "clock")]
        crate::clock::last_save(None);
        Console::flush();
        watchdog::reset()
    }

    fn power(&mut self, out: &mut dyn core::fmt::Write) -> core::fmt::Result {
        #[cfg(feature = "sleep")]
        {
            let uptime = self.uptime();
            auris_shell::power(out, how_it_sleeps(), uptime, crate::sleep::locks)?;
            last_use(out)?;
        }
        #[cfg(not(feature = "sleep"))]
        out.write_str(auris_shell::NEVER_SLEEPS)?;
        #[cfg(feature = "schedule")]
        crate::schedule::show(out)?;
        #[cfg(feature = "clock")]
        crate::clock::show(out)?;
        super::battery(self.cx, out)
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
                    #[cfg(feature = "task-times")]
                    ran: auris_kernel::processor_time(number),
                },
            );
        }
    }
}

impl Facts for Chip<'_> {
    fn layout(&mut self) -> &'static str {
        FLASH.name
    }

    fn slot(&mut self) -> Option<char> {
        running_slot().map(|slot| match slot {
            Slot::A => 'a',
            Slot::B => 'b',
        })
    }

    fn reset(&mut self) -> &'static str {
        match reset::reason() {
            Reset::PowerOn => "power or reset pin",
            Reset::Software => "restart",
            Reset::DeepSleep => "deep sleep",
            Reset::TimerWatchdog | Reset::RtcWatchdog => "watchdog",
            Reset::BrownOut => "low voltage",
            Reset::Sdio | Reset::Unknown(_) => "not known",
        }
    }
}

#[cfg(feature = "sleep")]
fn how_it_sleeps() -> auris_shell::Sleep {
    use auris_shell::Sleep;
    #[cfg(feature = "light-sleep")]
    if crate::sleep::settings().light {
        let asleep = crate::light::asleep();
        return Sleep::Light {
            times: asleep.times,
            by_pins: asleep.by_pins,
            slept: asleep.slept,
            latest: asleep.latest,
            margin: asleep.margin.micros() as u32,
            broken: asleep.broken,
        };
    }
    Sleep::Deep {
        every: crate::sleep::settings().wake_every,
        woken: crate::sleep::woken_from_deep(),
    }
}

#[cfg(feature = "sleep")]
fn last_use(out: &mut dyn core::fmt::Write) -> core::fmt::Result {
    use auris_shell::LastUse;

    use crate::itself::{self, By};
    let (ago, by) = itself::last_use();
    let by = match by {
        By::Start | By::TimedWake => LastUse::Other("the start or a wake-up"),
        By::Cable => LastUse::Other("the cable"),
        By::Program => LastUse::Other("the program"),
        By::Time => LastUse::Other("the time was set"),
        By::Pin(pin) => LastUse::Pin(pin),
    };
    let light = crate::sleep::settings().light;
    auris_shell::unused(out, itself::after(), light, ago, by)
}
