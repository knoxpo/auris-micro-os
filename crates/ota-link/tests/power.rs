//! An update on a device whose program asks the power service, with the rules of a real battery, a
//! made-up voltage and simulated flash. Each request takes half a second of made-up time.

#[path = "../../ota/tests/common/mod.rs"]
mod common;

use auris_boot::Slot;
use auris_ota::NotReady;
use auris_ota_link::{
    self as link, BUFFER, PART, Reason, Receiver, Reply, Request, Service, release_id,
};
use auris_power::{Battery, HOLD_US, Latest};
use common::*;

const STEP_US: u64 = 500_000;

enum Supply {
    Mains,
    /// The voltage now, or `None` if there is no battery to measure.
    Battery(Option<u32>),
}

struct Lamp {
    flash: Sim,
    service: Service,
    supply: Supply,
    rules: Battery,
    latest: Latest,
    now_us: u64,
}

impl Lamp {
    fn new(supply: Supply) -> Self {
        Self {
            flash: from_cable(),
            service: Service::new(),
            supply,
            rules: Battery::new(3500, 3700),
            latest: Latest::new(),
            now_us: STEP_US,
        }
    }

    /// What `ready` of a program says.
    fn ready(&self) -> Result<(), NotReady> {
        match self.supply {
            Supply::Mains => Ok(()),
            Supply::Battery(_) if self.latest.is_enough(self.now_us) => Ok(()),
            Supply::Battery(_) => Err(NotReady::Power),
        }
    }

    /// One more measurement, half a second later.
    fn wait(&mut self) {
        self.now_us += STEP_US;
        if let Supply::Battery(millivolts) = self.supply {
            let level = self.rules.update(self.now_us, millivolts);
            self.latest.set(self.now_us, level);
        }
    }

    /// The reply, as its kind and, for `Ready`, the next offset.
    fn ask(&mut self, request: Request) -> Reply<'static> {
        self.wait();
        let mut buffer = [0; 5000];
        let bytes = link::encode(&mut buffer, request.kind(), 1, |to| request.write(to)).unwrap();
        let mut line = Receiver::<BUFFER>::new();
        let mut sent = Vec::new();
        let ready = self.ready();
        for &byte in bytes {
            if let Some(frame) = line.take(byte) {
                let device = device(Slot::A);
                let reply = |reply: &[u8], _| sent.extend_from_slice(reply);
                self.service
                    .take(&frame, &device, &mut self.flash, || (), || ready, reply);
            }
        }
        let mut line = Receiver::<200>::new();
        for byte in sent {
            if let Some(frame) = line.take(byte) {
                return match Reply::read(&frame).unwrap() {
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
                    Reply::Status { .. } => panic!("nobody asked for it"),
                };
            }
        }
        panic!("no reply");
    }

    fn offer(&mut self, release: &Release) -> Reply<'static> {
        self.ask(Request::Offer {
            signature: &release.signature,
            manifest: &release.manifest,
        })
    }

    /// Sends parts until one is refused or this offset is reached.
    fn parts(&mut self, release: &Release, mut next: u32, end: u32) -> Reply<'static> {
        loop {
            let last = (next as usize + PART).min(release.image.len());
            let reply = self.ask(Request::Part {
                release: release_id(&release.manifest),
                offset: next,
                data: &release.image[next as usize..last],
            });
            match reply {
                Reply::Ready { next: to, .. } if to < end => next = to,
                _ => return reply,
            }
        }
    }

    fn finish(&mut self, release: &Release) -> Reply<'static> {
        self.ask(Request::Finish {
            release: release_id(&release.manifest),
        })
    }
}

const NO_POWER: Reply = Reply::Refused(Reason::Power);

fn next_of(reply: Reply) -> u32 {
    match reply {
        Reply::Ready { next, .. } => next,
        other => panic!("{other:?}"),
    }
}

#[test]
fn on_mains_it_takes_the_update() {
    let mut lamp = Lamp::new(Supply::Mains);
    let new = release(2);
    assert_eq!(next_of(lamp.offer(&new)), 0);
    assert_eq!(next_of(lamp.parts(&new, 0, SIZE)), SIZE);
    assert!(matches!(lamp.finish(&new), Reply::Done { .. }));
    assert_eq!(lamp.ready(), Ok(()));
    assert_eq!(boot(&mut lamp.flash).0, 2);
}

#[test]
fn without_a_battery_nothing_is_changed() {
    let new = release(2);
    // No voltage, and one that is far too low: an input that nothing is connected to.
    for voltage in [None, Some(142), Some(1104)] {
        let mut lamp = Lamp::new(Supply::Battery(voltage));
        let before = lamp.flash.data.clone();
        // Longer than a good battery needs to be trusted.
        for _ in 0..60 {
            assert_eq!(lamp.offer(&new), NO_POWER, "{voltage:?}");
        }
        assert!(lamp.flash.data == before && lamp.flash.log.is_empty());
    }
}

#[test]
fn a_falling_voltage_stops_it_and_it_goes_on_later() {
    let mut lamp = Lamp::new(Supply::Battery(Some(3900)));
    let new = release(2);
    assert_eq!(
        lamp.offer(&new),
        NO_POWER,
        "a good voltage has to last first"
    );
    while lamp.ready().is_err() {
        lamp.wait();
    }
    let half = next_of(lamp.offer(&new)) + SIZE / 2;
    let reached = next_of(lamp.parts(&new, 0, half));

    lamp.supply = Supply::Battery(Some(3300));
    let writes = lamp.flash.log.len();
    assert_eq!(lamp.parts(&new, reached, SIZE), NO_POWER);
    assert_eq!(lamp.offer(&new), NO_POWER);
    assert_eq!(lamp.flash.log.len(), writes, "something was written");

    lamp.supply = Supply::Battery(Some(3900));
    let good_since = lamp.now_us;
    while lamp.parts(&new, reached, reached + 1) == NO_POWER {}
    assert!(lamp.now_us - good_since >= HOLD_US);
    // Nothing that had arrived was lost.
    assert!(next_of(lamp.offer(&new)) > reached);
    let next = next_of(lamp.offer(&new));
    assert_eq!(next_of(lamp.parts(&new, next, SIZE)), SIZE);
    assert!(matches!(lamp.finish(&new), Reply::Done { .. }));

    // The program asks once more before the restart. The new version waits for that.
    lamp.supply = Supply::Battery(Some(3300));
    lamp.wait();
    assert_eq!(lamp.ready(), Err(NotReady::Power));
    assert!(lamp.service.is_selected());
    lamp.supply = Supply::Battery(Some(3900));
    while lamp.ready().is_err() {
        lamp.wait();
    }
    assert_eq!(boot(&mut lamp.flash).0, 2);
}

/// An answer about the voltage wears off, so a program that measures no more takes no update.
#[test]
fn an_old_measurement_is_no_yes() {
    let mut lamp = Lamp::new(Supply::Battery(Some(3900)));
    while lamp.ready().is_err() {
        lamp.wait();
    }
    lamp.now_us += 31_000_000;
    assert_eq!(lamp.ready(), Err(NotReady::Power));
}
