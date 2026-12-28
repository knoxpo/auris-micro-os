//! The computer's side of `auris-ota-link`: it asks, waits for the reply, and asks again.

use std::{
    io,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    thread::sleep,
    time::{Duration, Instant},
};

use auris_ota_link::{MAX_PART, Reason, Receiver, Reply, Request, State, encode, release_id, room};

use crate::{
    monitor::{self, STOP},
    output::Failure,
    serial::Serial,
    ui,
};

use super::release::{self, Release};

const SECTOR: usize = 4096;
/// How often to look for a reply.
const PAUSE: Duration = Duration::from_millis(2);
/// How often each request is sent, and how long to wait for its reply. The device needs 1.3 s for an
/// offer, one second more if it goes on with the largest image, and 0.04 s for a part. A finish also
/// takes up to one second. It is asked for again soon, because the device restarts 1.5 s after it.
const HELLO: (u32, Duration) = (6, Duration::from_millis(1000));
const OFFER: (u32, Duration) = (4, Duration::from_millis(4000));
const PART: (u32, Duration) = (8, Duration::from_millis(1500));
const FINISH: (u32, Duration) = (15, Duration::from_millis(1000));
/// How often a device may stay where it is or go back, before it gets any further.
const NO_PROGRESS: u32 = 5;
/// How long a program may say in the middle of a transfer that it is not ready, and how often it is
/// asked.
const NOT_READY: Duration = Duration::from_secs(30);
const ASK_AGAIN: Duration = Duration::from_millis(500);
/// For the restart, the start and a trial without a supervisor, which take about 10 s.
const RESULT: Duration = Duration::from_secs(45);
/// If the new version answers. With a supervisor, it has 60 s for its self-test, and then the old one
/// has to start.
const TRIAL: Duration = Duration::from_secs(90);

pub struct Link {
    serial: Serial,
    port: PathBuf,
    number: u16,
    receiver: Receiver<256>,
}

pub struct Status {
    pub version: [u16; 3],
    pub state: State,
    pub product: String,
}

/// A reply that belongs to a request.
enum Answer {
    Status(Status),
    Ready { next: u32, part: u16 },
    Done,
    Refused(Reason),
}

impl Link {
    pub fn open(port: &Path) -> Result<Self, Failure> {
        let serial = Serial::open(port)?;
        serial.release().map_err(|e| monitor::lost(port, &e))?;
        // Replies to an earlier `auris` may still arrive, so the numbers do not start the same.
        let now = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
        Ok(Self {
            serial,
            port: port.to_owned(),
            number: now.subsec_micros() as u16,
            receiver: Receiver::new(),
        })
    }

    pub fn first_status(&mut self) -> Result<Status, Failure> {
        match self.ask(&Request::Hello, HELLO)? {
            Some(Answer::Status(status)) => Ok(status),
            Some(Answer::Refused(reason)) => Err(refused(reason)),
            Some(_) => Err(self.strange()),
            None => Err(Failure::device(format!(
                "nothing on {} answers. The device has to run a program that takes updates over the cable. A new one needs `auris flash` once",
                self.port.display()
            ))),
        }
    }

    /// Sends everything that the device does not have yet, and returns where it went on. `old` is
    /// the version that it runs.
    ///
    /// The reply to the finish can get lost right before the restart. Then the release is offered
    /// again, and a device that runs it says so.
    pub fn send(&mut self, release: &Release, old: &str) -> Result<u32, Failure> {
        let (id, size) = (release_id(release.manifest), release.image.len());
        let offer = Request::Offer {
            signature: &release.signature,
            manifest: release.manifest,
        };
        let progress = ui::Progress::new(size as u64);
        let mut first = None;
        let mut tries = 0;
        let mut request = offer;
        let (mut best, mut last) = (0, 0);
        let mut finished = false;
        let mut not_ready = None;
        loop {
            let times = match request {
                Request::Part { .. } => PART,
                Request::Finish { .. } => FINISH,
                _ => OFFER,
            };
            let answer = self.ask(&request, times);
            let with_hint = |failure: Failure| {
                failure.with_hint(&if finished {
                    MAY_HAVE_IT.into()
                } else {
                    stopped(best, size, old)
                })
            };
            let answer = answer.map_err(with_hint)?;
            if let Some(Answer::Refused(
                reason @ (Reason::Busy | Reason::Power | Reason::OutputActive),
            )) = answer
                && first.is_some()
            {
                let since = *not_ready.get_or_insert_with(Instant::now);
                if since.elapsed() > NOT_READY {
                    return Err(with_hint(refused(reason)));
                }
                sleep(ASK_AGAIN);
                continue;
            }
            not_ready = None;
            let (next, part) = match answer {
                Some(Answer::Done) => return Ok(first.unwrap_or(0)),
                Some(Answer::Ready { next, part }) if next as usize <= size && part > 0 => {
                    (next as usize, usize::from(part))
                }
                // It has restarted, or did not know it. It says itself where it goes on.
                Some(Answer::Refused(Reason::NoOffer)) if tries < NO_PROGRESS => {
                    tries += 1;
                    request = offer;
                    continue;
                }
                Some(Answer::Refused(Reason::SameVersion | Reason::OnTrial)) if finished => {
                    return Ok(first.unwrap_or(0));
                }
                Some(Answer::Refused(reason)) => return Err(refused(reason)),
                Some(_) => return Err(self.strange()),
                None if matches!(request, Request::Finish { .. }) => {
                    request = offer;
                    continue;
                }
                None => {
                    let failure = Failure::device(format!(
                        "the device on {} does not answer any more",
                        self.port.display()
                    ));
                    return Err(with_hint(failure));
                }
            };
            first.get_or_insert(next as u32);
            // After a restart it sends some of it again, which is neither.
            if next > best {
                tries = 0;
            } else if next <= last {
                tries += 1;
            }
            last = next;
            if tries > NO_PROGRESS {
                return Err(self.strange());
            }
            best = best.max(next);
            progress.show(next as u64);
            finished = next == size;
            request = if next == size {
                Request::Finish { release: id }
            } else {
                let sector = next / SECTOR * SECTOR + SECTOR;
                let end = (next + part.min(MAX_PART)).min(sector).min(size);
                Request::Part {
                    release: id,
                    offset: next as u32,
                    data: &release.image[next..end],
                }
            };
        }
    }

    /// Waits until the new version has proved itself.
    pub fn result(&mut self, new: [u16; 3]) -> Result<(), Failure> {
        let _busy = ui::Busy::new("Waiting for the new version");
        let begin = Instant::now();
        let mut end = begin + RESULT;
        let mut last = None;
        while Instant::now() < end {
            let answer = self.ask(&Request::Hello, (1, HELLO.1));
            if let Some(Answer::Status(status)) = answer.map_err(|e| e.with_hint(HAS_IT))? {
                match status.state {
                    State::Good if status.version == new => return Ok(()),
                    State::Good => {
                        return Err(Failure::failed(format!(
                            "{} did not start, or did not prove that it works. The device went back to {}. `auris inspect crashes` may say why. If signed start is on there, the release also has to be signed with its start key",
                            release::version(new),
                            release::version(status.version)
                        )));
                    }
                    State::OnTrial => end = begin + TRIAL,
                    State::Restarting => {}
                }
                last = Some(status.state);
                sleep(Duration::from_millis(300));
            }
        }
        let what = match last {
            Some(State::Restarting) => {
                "the device has the new version, but has not restarted yet. Its program may wait for a good moment. The new version starts at the next restart"
            }
            Some(State::OnTrial) => {
                "the new version runs, and has not confirmed itself yet. If it does not, the old one comes back at the next restart"
            }
            _ => {
                "the device took the new version, and does not answer since its restart. That program may not take updates over the cable. See what it prints with `auris monitor`"
            }
        };
        Err(Failure::device(what))
    }

    /// Sends a request until its reply comes. None if none came.
    fn ask(
        &mut self,
        request: &Request,
        (tries, wait): (u32, Duration),
    ) -> Result<Option<Answer>, Failure> {
        self.number = self.number.wrapping_add(1);
        let mut buffer = [0; room(8 + MAX_PART)];
        let bytes = encode(&mut buffer, request.kind(), self.number, |to| {
            request.write(to)
        })
        .expect("no request is longer");
        let port = &self.port;
        for _ in 0..tries {
            let lost = |e: io::Error| monitor::lost(port, &e);
            self.serial.write(bytes).map_err(lost)?;
            let sent = Instant::now();
            while sent.elapsed() < wait {
                if STOP.load(Ordering::Relaxed) {
                    return Err(Failure::failed("stopped by Ctrl-C"));
                }
                let mut bytes = [0; 4096];
                let count = self.serial.read(&mut bytes).map_err(lost)?;
                if count == 0 {
                    sleep(PAUSE);
                }
                for &byte in &bytes[..count] {
                    // Everything else is text of the program, or late.
                    if let Some(frame) = self.receiver.take(byte)
                        && frame.number == self.number
                        && let Some(answer) = Reply::read(&frame).and_then(|r| fits(request, r))
                    {
                        return Ok(Some(answer));
                    }
                }
            }
        }
        Ok(None)
    }

    fn strange(&self) -> Failure {
        Failure::device(format!(
            "the device on {} answers in a way that this version of `auris` does not know",
            self.port.display()
        ))
    }
}

/// For a break after the finish was sent, and for one while the device restarts.
const MAY_HAVE_IT: &str = "Everything was sent, so the device may have the new version already, and then restarts with it by itself. Run the same command again to see";
const HAS_IT: &str = "The device has the new version, and starts it by itself. If that does not prove that it works, the old one comes back";

/// The transfer broke. What the device has of it stays there.
fn stopped(sent: usize, size: usize, old: &str) -> String {
    format!(
        "{} of {} KiB were sent, and the device still runs {old}. Run the same command again, and it goes on",
        sent / 1024,
        size.div_ceil(1024)
    )
}

/// Only what is about the same release counts.
fn fits(request: &Request, reply: Reply) -> Option<Answer> {
    let asked = match request {
        Request::Hello => None,
        Request::Offer { manifest, .. } => Some(release_id(manifest)),
        Request::Part { release, .. } | Request::Finish { release } => Some(*release),
    };
    match reply {
        Reply::Status {
            version,
            state,
            product,
        } if asked.is_none() => Some(Answer::Status(Status {
            version,
            state,
            product: product.to_owned(),
        })),
        Reply::Ready {
            release,
            next,
            part,
        } if asked == Some(release) => Some(Answer::Ready { next, part }),
        Reply::Done { release } if asked == Some(release) => Some(Answer::Done),
        Reply::Refused(reason) => Some(Answer::Refused(reason)),
        _ => None,
    }
}

fn refused(reason: Reason) -> Failure {
    let why = match reason {
        Reason::NoUpdates => {
            "it has room for one program only, or no place to update. Use `auris flash`"
        }
        Reason::Manifest => "it cannot read what the release says about itself",
        Reason::Signature => {
            "it does not know the key of this release, or the release was changed. Sign it with the key whose public half is in the program"
        }
        Reason::Product => "the release is for another product",
        Reason::BoardRevision => "the release is not for its board revision",
        Reason::Target => "the release is for another profile, flash size or chip",
        Reason::Size => "the program is too large for it",
        Reason::SameVersion => "it runs this version already",
        Reason::OlderVersion => "it runs a newer version",
        Reason::OlderEpoch => {
            "the release has an older security epoch than one that it has confirmed. Raise the epoch in the `update::Product` of the program"
        }
        Reason::Bootloader => "the release needs a newer bootloader",
        Reason::FlashLayout => "the release needs another flash layout",
        Reason::Busy => "it is busy. Try again later",
        Reason::Power => "it has too little power. Charge or connect it first",
        Reason::OutputActive => "one of its outputs is on. Turn it off first",
        Reason::OnTrial => {
            "its own version is on trial after an update, for a few seconds or up to a minute. Try again then"
        }
        Reason::Flash => "its flash cannot be read or written",
        Reason::Part => "it cannot use the length of a part",
        Reason::WrongImage => "what arrived is not the program that was signed",
        Reason::NoOffer => "it forgets the release each time",
    };
    Failure::failed(format!("the device refused the release: {why}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_about_another_release_does_not_count() {
        let part = |release| Request::Part {
            release,
            offset: 0,
            data: &[1],
        };
        let ready = Reply::Ready {
            release: 7,
            next: 0,
            part: 1024,
        };
        let done = Reply::Done { release: 7 };
        for reply in [ready, done] {
            assert!(fits(&part(7), reply).is_some());
            assert!(fits(&Request::Finish { release: 7 }, reply).is_some());
            assert!(fits(&part(8), reply).is_none());
            assert!(fits(&Request::Finish { release: 8 }, reply).is_none());
            assert!(fits(&Request::Hello, reply).is_none());
        }
        let status = Reply::Status {
            version: [1, 0, 0],
            state: State::Good,
            product: "lamp",
        };
        assert!(fits(&Request::Hello, status).is_some());
        assert!(fits(&part(7), status).is_none());
    }
}
