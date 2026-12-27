//! The device's side.

use auris_boot::{Flash, IMAGE_RECORD_LEN, ImageRecord};
use auris_ota::{Device, Error, Manifest, NotReady, Update, Verifier};

use crate::{
    MAX_PRODUCT, Reason, Receiver, Reply, Request, State,
    frame::{encode, room},
    release_id,
};

/// The longest part that a device takes. The computer waits for a reply after each one, so no bytes
/// arrive while flash is erased. A longer part would need a larger buffer and save little time.
pub const PART: usize = 1024;
/// Holds the frame of one part, which is the longest that a device takes.
pub const BUFFER: usize = room(4 + 4 + PART);
const REPLY: usize = room(6 + 1 + MAX_PRODUCT);

/// Takes updates that arrive byte by byte.
///
/// It may be dropped at any time. The next one goes on where the progress was saved last.
#[derive(Default)]
pub struct Service {
    line: Receiver<BUFFER>,
    state: Progress,
}

#[derive(Default)]
#[expect(
    clippy::large_enum_variant,
    reason = "there is only one, and no memory to box it"
)]
enum Progress {
    #[default]
    Idle,
    /// The release and what is there of it.
    Receives(u32, Update),
    /// This release starts at the next restart.
    Selected(u32),
}

impl Service {
    pub const fn new() -> Self {
        Self {
            line: Receiver::new(),
            state: Progress::Idle,
        }
    }

    /// Takes the next byte of the line. If it ends a request, that is done, and `send` gets the
    /// reply. Everything that is not a request is ignored.
    ///
    /// `flash` is limited to what an update needs, with `pause` as in [`Device::limit`]. `ready` is
    /// asked as in [`Device::begin`]. Each call erases two sectors of flash at most.
    pub fn take<F: Flash, V: Verifier>(
        &mut self,
        byte: u8,
        device: &Device<V>,
        flash: &mut F,
        pause: impl FnMut(),
        ready: impl FnOnce(&Manifest) -> Result<(), NotReady>,
        send: impl FnOnce(&[u8]),
    ) {
        let Some(frame) = self.line.take(byte) else {
            return;
        };
        let Some(request) = Request::read(&frame) else {
            return;
        };
        let mut flash = device.limit(flash, pause);
        let reply = self
            .state
            .answer(request, device, &mut flash, ready)
            .unwrap_or_else(Reply::Refused);
        let mut buffer = [0; REPLY];
        if let Ok(bytes) = encode(&mut buffer, reply.kind(), frame.number, |to| {
            reply.write(to)
        }) {
            send(bytes);
        }
    }

    /// Whether a new version waits for the restart. The program restarts the device when that does
    /// no harm. A little later is better, so that the reply gets out and can be asked for again.
    pub fn is_selected(&self) -> bool {
        matches!(self.state, Progress::Selected(_))
    }
}

impl Progress {
    fn answer<'d, F: Flash, V: Verifier>(
        &mut self,
        request: Request,
        device: &Device<'d, V>,
        flash: &mut F,
        ready: impl FnOnce(&Manifest) -> Result<(), NotReady>,
    ) -> Result<Reply<'d>, Reason> {
        match request {
            Request::Hello => self.status(device, flash),
            Request::Offer {
                signature,
                manifest,
            } => {
                let release = release_id(manifest);
                match self {
                    // The reply was lost, or the computer came back.
                    Self::Receives(_, update) if update.is_of(manifest) => {}
                    Self::Selected(selected) if *selected == release => {}
                    _ => {
                        let update = device.begin(flash, manifest, signature, ready);
                        let update = update.map_err(|e| self.failed(e))?;
                        *self = Self::Receives(release, update);
                    }
                }
                self.next(release)
            }
            Request::Part {
                release,
                offset,
                data,
            } => {
                if let Self::Receives(current, update) = self
                    && *current == release
                {
                    match update.write(flash, offset, data) {
                        // Another part than the next one. The reply says which that is.
                        Ok(()) | Err(Error::Offset(_)) => {}
                        Err(e) => return Err(self.failed(e)),
                    }
                }
                self.next(release)
            }
            Request::Finish { release } => {
                if let Self::Receives(current, update) = self
                    && *current == release
                {
                    match update.finish(flash) {
                        Ok(()) => *self = Self::Selected(release),
                        Err(Error::Offset(_)) => {}
                        Err(e) => return Err(self.failed(e)),
                    }
                }
                self.next(release)
            }
        }
    }

    /// After a flash error, only `begin` knows what is in the slot.
    fn failed<E>(&mut self, error: Error<E>) -> Reason {
        if matches!(error, Error::Boot(_)) {
            *self = Self::Idle;
        }
        error.into()
    }

    fn next<'d>(&self, release: u32) -> Result<Reply<'d>, Reason> {
        match self {
            Self::Receives(current, update) if *current == release => Ok(Reply::Ready {
                release,
                next: update.written(),
                part: PART as u16,
            }),
            Self::Selected(current) if *current == release => Ok(Reply::Done { release }),
            _ => Err(Reason::NoOffer),
        }
    }

    fn status<'d, F: Flash, V>(
        &self,
        device: &Device<'d, V>,
        flash: &mut F,
    ) -> Result<Reply<'d>, Reason> {
        let mut record = [0; IMAGE_RECORD_LEN];
        let at = device.layout.image_record(device.running);
        flash.read(at, &mut record).map_err(|_| Reason::Flash)?;
        let image = ImageRecord::from_bytes(&record).ok_or(Reason::Flash)?;
        let on_trial = auris_boot::on_trial(flash, &device.layout, device.running)
            .map_err(|_| Reason::Flash)?;
        Ok(Reply::Status {
            version: image.version,
            state: match self {
                Self::Selected(_) => State::Restarting,
                _ if on_trial => State::OnTrial,
                _ => State::Good,
            },
            product: device.product,
        })
    }
}
