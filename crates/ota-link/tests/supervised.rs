//! An update over the cable to a program with a supervisor, from the offer to the confirmation. Time
//! is simulated: flash and the hash take as long as on a slow device, and only a pause lets the less
//! urgent threads run.

#[path = "../../ota/tests/common/mod.rs"]
mod common;

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use auris_boot::{Flash, Reason as Started, Slot};
use auris_chip_esp32::SETTINGS;
use auris_kernel::{Duration, Instant};
use auris_ota::{Device, epoch};
use auris_ota_link::{
    BUFFER, PART, Reason, Receiver, Reply, Request, Service, State, encode as frame, release_id,
};
use auris_supervisor::{CheckIn, Step, Supervisor, Watch};
use common::*;

/// One erase can take this long at worst.
const ERASE: u64 = 400_000;
const PROGRAM: u64 = 5_000;
/// For each byte. The largest image of a real device takes one second to read and hash, so the small
/// one here does too.
const HASH_NS: u64 = 1_000_000_000 / SIZE as u64;
const SIGNATURE: u64 = 160_000;
/// As in the port.
const PAUSE: u64 = 2_000;
const LINE: u64 = 91_000;

/// Time, the supervisor, which runs as soon as its time has come, and one less urgent thread.
struct Clock {
    now: u64,
    step_at: u64,
    watch: Watch,
    sensor: &'static CheckIn,
    stuck: bool,
    to_confirm: bool,
    reset_by: Option<Step>,
}

impl Clock {
    /// Something runs that is less urgent than the supervisor, and more than the sensor.
    fn work(&mut self, time: u64) {
        self.now += time;
        while self.now >= self.step_at && self.reset_by.is_none() {
            let wait = match self.watch.step(Instant::from_micros(self.now)) {
                Step::Wait(time) => time,
                Step::Confirm(time) => {
                    self.to_confirm = true;
                    time
                }
                step => {
                    self.reset_by = Some(step);
                    return;
                }
            };
            self.step_at = self.now + wait.as_micros();
        }
    }

    fn rest(&mut self, time: u64) {
        if !self.stuck {
            self.sensor.check_in_at(Instant::from_micros(self.now));
        }
        self.work(time);
    }
}

struct Timed<'a>(&'a mut Sim, &'a std::cell::RefCell<Clock>);

impl Flash for Timed<'_> {
    type Error = PowerCut;
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), PowerCut> {
        self.1.borrow_mut().work(buf.len() as u64 * HASH_NS / 1000);
        self.0.read(offset, buf)
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), PowerCut> {
        self.1.borrow_mut().work(PROGRAM);
        self.0.program(offset, data)
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), PowerCut> {
        self.1.borrow_mut().work(ERASE);
        self.0.erase_sector(offset)
    }
}

/// Says no until a test wants a yes.
static DISPLAY_WORKS: AtomicBool = AtomicBool::new(false);

struct Running {
    flash: Sim,
    slot: Slot,
    /// The epoch in the program, as in `auris::update::Product`.
    own: u32,
    lowest: u32,
    service: Service,
    clock: std::cell::RefCell<Clock>,
}

impl Running {
    /// Starts whatever the bootloader chooses. Version 1 has the epoch 2, and version 2 has 3.
    fn start(mut flash: Sim) -> Self {
        let choice = auris_boot::choose(&mut flash, &LAYOUT).unwrap();
        let sensor: &_ = Box::leak(Box::new(CheckIn::new(
            "sensor",
            Duration::from_millis(1000),
        )));
        let supervisor: &_ = Box::leak(Box::new(
            Supervisor::new(Box::leak(Box::new([sensor])))
                .self_test(&[("display", || DISPLAY_WORKS.load(Relaxed))]),
        ));
        let on_trial = auris_boot::on_trial(&mut flash, &LAYOUT, choice.slot).unwrap();
        assert_eq!(on_trial, choice.reason == Started::Trial);
        let mut running = Self {
            flash,
            slot: choice.slot,
            own: u32::from(choice.image.version[1]) + 1,
            lowest: 0,
            service: Service::new(),
            clock: std::cell::RefCell::new(Clock {
                now: 0,
                step_at: 0,
                watch: Watch::new(supervisor, on_trial, Instant::from_micros(0)),
                sensor,
                stuck: false,
                to_confirm: false,
                reset_by: None,
            }),
        };
        running.raise();
        running
    }

    fn raise(&mut self) {
        let clock = &self.clock;
        let mut flash = Timed(&mut self.flash, clock);
        let pause = || clock.borrow_mut().rest(PAUSE);
        let (slot, own) = (self.slot, self.own);
        let lowest = epoch::raise_in(&mut flash, SETTINGS, &LAYOUT, slot, "lamp", own, pause);
        self.lowest = lowest.unwrap().epoch;
    }

    /// Nothing arrives for this many milliseconds.
    fn idle(&mut self, ms: u64) {
        for _ in 0..ms / 10 {
            let clock = self.clock.get_mut();
            clock.rest(10_000);
            if std::mem::take(&mut clock.to_confirm) {
                auris_boot::confirm(&mut self.flash, &LAYOUT, self.slot).unwrap();
                clock.watch.confirmed();
                self.raise();
            }
        }
    }

    fn reset_by(&mut self) -> Option<Step> {
        self.clock.get_mut().reset_by.take()
    }

    fn ask(&mut self, request: Request) -> Reply<'static> {
        self.clock.get_mut().rest(LINE);
        let device = Device {
            epoch: self.lowest.max(self.own),
            ..device(self.slot)
        };
        let mut buffer = [0; 5000];
        let bytes = frame(&mut buffer, request.kind(), 1, |to| request.write(to)).unwrap();
        let clock = &self.clock;
        let mut flash = Timed(&mut self.flash, clock);
        let (mut line, mut sent) = (Receiver::<BUFFER>::new(), Vec::new());
        for &byte in bytes.iter() {
            let Some(asked) = line.take(byte) else {
                continue;
            };
            let pause = || clock.borrow_mut().rest(PAUSE);
            self.service.take(
                &asked,
                &device,
                &mut flash,
                pause,
                || Ok(()),
                |reply, checked| {
                    if checked {
                        clock.borrow_mut().work(SIGNATURE);
                    }
                    sent.extend(reply);
                },
            );
        }
        let mut receiver = Receiver::<200>::new();
        sent.iter()
            .find_map(|&byte| {
                Some(match Reply::read(&receiver.take(byte)?).unwrap() {
                    Reply::Status { version, state, .. } => Reply::Status {
                        version,
                        state,
                        product: "",
                    },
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
                })
            })
            .expect("a reply")
    }

    fn status(&mut self) -> (u16, State) {
        match self.ask(Request::Hello) {
            Reply::Status { version, state, .. } => (version[1], state),
            other => panic!("{other:?}"),
        }
    }

    fn offer(&mut self, release: &Release) -> Reply<'static> {
        self.ask(Request::Offer {
            signature: &release.signature,
            manifest: &release.manifest,
        })
    }

    /// Sends everything up to `end`.
    fn send(&mut self, new: &Release, end: u32) {
        let release = release_id(&new.manifest);
        let mut reply = self.offer(new);
        while let Reply::Ready { next, .. } = reply
            && next < end
        {
            let (at, last) = (next as usize, (next as usize + PART).min(new.image.len()));
            reply = self.ask(Request::Part {
                release,
                offset: next,
                data: &new.image[at..last],
            });
        }
        assert!(matches!(reply, Reply::Ready { .. }), "{reply:?}");
    }

    fn install(&mut self, new: &Release) {
        self.send(new, SIZE);
        let release = release_id(&new.manifest);
        let reply = self.ask(Request::Finish { release });
        assert_eq!(reply, Reply::Done { release });
        self.idle(1500);
        assert!(self.service.is_selected());
    }
}

fn signed(version: u16, epoch: u32) -> Release {
    let manifest = encode(&auris_ota::Manifest {
        epoch,
        ..manifest(version)
    });
    Release {
        signature: fake_signature(&manifest),
        manifest,
        image: image(version).to_vec(),
    }
}

fn first() -> Running {
    // The settings were never prepared, so the first start erases them.
    let mut device = Running::start(from_cable());
    assert_eq!((device.lowest, device.reset_by()), (2, None));
    device
}

#[test]
fn an_update_does_not_trip_the_supervisor() {
    let mut device = first();
    let new = signed(2, 3);
    device.send(&new, SIZE / 2);
    // It goes on after a break, which reads and hashes what is there.
    let mut device = Running::start(device.flash);
    device.install(&new);
    assert_eq!(device.reset_by(), None);
}

#[test]
fn a_thread_that_hangs_during_an_update_is_noticed() {
    let mut device = first();
    device.send(&signed(2, 3), SIZE / 4);
    assert_eq!(device.reset_by(), None);
    device.clock.get_mut().stuck = true;
    device.send(&signed(2, 3), SIZE / 2);
    let late = Step::Late {
        thread: "sensor",
        limit: Duration::from_millis(1000),
    };
    assert_eq!(device.reset_by(), Some(late));
}

#[test]
fn the_self_test_decides_and_the_epoch_follows() {
    let new = signed(2, 3);
    let mut device = first();
    device.install(&new);
    let mut device = Running::start(device.flash);
    assert_eq!(device.status(), (2, State::OnTrial));
    // Without a supervisor, five seconds would have been enough.
    device.idle(50_000);
    assert_eq!(
        (device.status(), device.reset_by()),
        ((2, State::OnTrial), None)
    );
    assert_eq!(device.offer(&signed(3, 3)), Reply::Refused(Reason::OnTrial));
    device.idle(12_000);
    assert_eq!(device.reset_by(), Some(Step::Failed("display")));
    assert_eq!(device.lowest, 2, "raised without a confirmation");

    // The old version is back, and takes the same release once more.
    let mut device = Running::start(device.flash);
    assert_eq!((device.status(), device.lowest), ((1, State::Good), 2));
    device.install(&new);
    let mut device = Running::start(device.flash);
    device.idle(8000);
    assert_eq!(device.status(), (2, State::OnTrial));
    DISPLAY_WORKS.store(true, Relaxed);
    device.idle(200);
    assert_eq!(
        (device.status(), device.reset_by()),
        ((2, State::Good), None)
    );
    assert_eq!(device.lowest, 3);
    assert_eq!(
        device.offer(&signed(3, 2)),
        Reply::Refused(Reason::OlderEpoch)
    );

    // Somebody writes version 1 over the cable again. What the settings hold counts, not its own number.
    let mut flash = device.flash;
    put(&mut flash, Slot::A, 1);
    flash.data[CHOICE.start as usize..CHOICE.end as usize].fill(0xFF);
    let mut device = Running::start(flash);
    assert_eq!((device.status(), device.own), ((1, State::Good), 2));
    assert_eq!(
        device.offer(&signed(3, 2)),
        Reply::Refused(Reason::OlderEpoch)
    );
    assert!(matches!(device.offer(&signed(3, 3)), Reply::Ready { .. }));
}
