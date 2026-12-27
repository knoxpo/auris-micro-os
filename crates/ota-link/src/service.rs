//! The device's side.

use auris_boot::{Flash, IMAGE_RECORD_LEN, ImageRecord};
use auris_ota::{Device, Error, NotReady, Update, Verifier};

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
    transfer: Option<Transfer>,
}

struct Transfer {
    release: u32,
    update: Update,
    /// It starts at the next restart.
    selected: bool,
}

impl Service {
    pub const fn new() -> Self {
        Self {
            line: Receiver::new(),
            transfer: None,
        }
    }

    /// Takes the next byte of the line. If it ends a request, that is done, and `send` gets the
    /// reply. Everything that is not a request is ignored.
    ///
    /// `flash` is limited to what an update needs, with `pause` as in [`Device::limit`]. `ready`
    /// says whether the device may update now. It is asked before each change to flash, and a no
    /// keeps what has arrived. Each call erases three sectors of flash at most, and
    /// nearly always one.
    ///
    /// `send` also hears whether this took a signature check. Everybody can ask for one, and it
    /// takes long. So rest before that reply is sent, or a flood of offers takes all the time.
    pub fn take<F: Flash, V: Verifier>(
        &mut self,
        byte: u8,
        device: &Device<V>,
        flash: &mut F,
        pause: impl FnMut(),
        ready: impl FnOnce() -> Result<(), NotReady>,
        send: impl FnOnce(&[u8], bool),
    ) {
        let Some(frame) = self.line.take(byte) else {
            return;
        };
        let Some(request) = Request::read(&frame) else {
            return;
        };
        let mut flash = device.limit(flash, pause);
        let mut checked = false;
        let reply = answer(
            &mut self.transfer,
            request,
            device,
            &mut flash,
            ready,
            &mut checked,
        )
        .unwrap_or_else(Reply::Refused);
        let mut buffer = [0; REPLY];
        if let Ok(bytes) = encode(&mut buffer, reply.kind(), frame.number, |to| {
            reply.write(to)
        }) {
            send(bytes, checked);
        }
    }

    /// Whether a new version waits for the restart. The program restarts the device when that does
    /// no harm. A little later is better, so that the reply gets out and can be asked for again.
    pub fn is_selected(&self) -> bool {
        self.transfer.as_ref().is_some_and(|t| t.selected)
    }
}

fn answer<'d, F: Flash, V: Verifier>(
    transfer: &mut Option<Transfer>,
    request: Request,
    device: &Device<'d, V>,
    flash: &mut F,
    ready: impl FnOnce() -> Result<(), NotReady>,
    checked: &mut bool,
) -> Result<Reply<'d>, Reason> {
    let release = match request {
        Request::Hello => {
            let selected = transfer.as_ref().is_some_and(|t| t.selected);
            return status(device, flash, selected);
        }
        Request::Offer { manifest, .. } => release_id(manifest),
        Request::Part { release, .. } | Request::Finish { release } => release,
    };
    // The reply was lost, or the computer came back.
    let known = transfer.as_mut().filter(|t| match request {
        Request::Offer { manifest, .. } => t.update.is_of(manifest),
        _ => t.release == release,
    });
    let result = match (known, request) {
        (Some(t), _) if t.selected => return Ok(Reply::Done { release }),
        (Some(t), request) => {
            ready()?;
            match request {
                Request::Part { offset, data, .. } => t.update.write(flash, offset, data),
                Request::Finish { .. } => t.update.finish(flash).map(|()| t.selected = true),
                _ => Ok(()),
            }
        }
        (
            None,
            Request::Offer {
                signature,
                manifest,
            },
        ) => {
            *checked = true;
            let update = device.begin(flash, manifest, signature, |_| ready());
            update.map(|update| {
                *transfer = Some(Transfer {
                    release,
                    update,
                    selected: false,
                });
            })
        }
        (None, _) => return Err(Reason::NoOffer),
    };
    match result {
        // Another part than the next one. The reply says which that is.
        Ok(()) | Err(Error::Offset(_)) => {}
        Err(error) => {
            // After a flash error, only `begin` knows what is in the slot.
            if matches!(error, Error::Boot(_)) {
                *transfer = None;
            }
            return Err(error.into());
        }
    }
    let t = transfer.as_ref().ok_or(Reason::NoOffer)?;
    Ok(if t.selected {
        Reply::Done { release }
    } else {
        Reply::Ready {
            release,
            next: t.update.written(),
            part: PART as u16,
        }
    })
}

fn status<'d, F: Flash, V>(
    device: &Device<'d, V>,
    flash: &mut F,
    selected: bool,
) -> Result<Reply<'d>, Reason> {
    let mut record = [0; IMAGE_RECORD_LEN];
    let at = device.layout.image_record(device.running);
    flash.read(at, &mut record).map_err(|_| Reason::Flash)?;
    let image = ImageRecord::from_bytes(&record).ok_or(Reason::Flash)?;
    let on_trial =
        auris_boot::on_trial(flash, &device.layout, device.running).map_err(|_| Reason::Flash)?;
    Ok(Reply::Status {
        version: image.version,
        state: match selected {
            true => State::Restarting,
            false if on_trial => State::OnTrial,
            false => State::Good,
        },
        product: device.product,
    })
}
