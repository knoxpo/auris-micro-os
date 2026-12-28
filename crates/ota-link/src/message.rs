//! What the computer asks and what the device answers.
//!
//! Numbers have the lowest byte first. A message with any other length than described here is no
//! message.
//!
//! | Kind | Request | Holds |
//! |---|---|---|
//! | 1 | Hello | Nothing |
//! | 2 | Offer | Signature, 64 bytes. Then the manifest, up to 256 |
//! | 3 | Part | Release, 4 bytes. Offset, 4 bytes. Then bytes of the image, 1 to 4096 |
//! | 4 | Finish | Release, 4 bytes |
//!
//! | Kind | Reply | Holds |
//! |---|---|---|
//! | 129 | Status | Version, 3 times 2 bytes. State, 1 byte. Then the product as text, up to 32 |
//! | 130 | Ready | Release, 4 bytes. Offset of the next part, 4 bytes. Largest part, 2 bytes |
//! | 131 | Done | Release, 4 bytes |
//! | 132 | Refused | Reason, 1 byte |

use auris_ota::{Error, MAX_MANIFEST, NotReady, Refusal, Signature};

use crate::frame::{Frame, Writer};

/// No part is longer, which is one sector of flash. The device may ask for shorter ones.
pub const MAX_PART: usize = 4096;
pub const MAX_PRODUCT: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request<'a> {
    /// Who is there?
    Hello,
    /// May this release be installed? The reply says where to begin. After a break, that is where
    /// it stopped.
    Offer {
        signature: &'a Signature,
        manifest: &'a [u8],
    },
    /// The bytes of the image from `offset`.
    Part {
        release: u32,
        offset: u32,
        data: &'a [u8],
    },
    /// Everything was sent. Check it, select it and restart.
    Finish { release: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply<'a> {
    Status {
        /// The one that runs.
        version: [u16; 3],
        state: State,
        product: &'a str,
    },
    /// Go on with the part at `next`.
    Ready {
        release: u32,
        next: u32,
        part: u16,
    },
    /// The new version is in flash, was checked, and starts at the next restart.
    Done {
        release: u32,
    },
    Refused(Reason),
}

/// How the running version is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum State {
    /// It is the one that starts after every reset.
    Good = 0,
    /// It has not confirmed yet that it works.
    OnTrial = 1,
    /// Another version is selected, and the restart is about to come.
    Restarting = 2,
}

/// Why the device said no.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Reason {
    NoUpdates = 1,
    Manifest = 2,
    Signature = 3,
    Product = 4,
    BoardRevision = 5,
    Target = 6,
    Size = 7,
    SameVersion = 8,
    OlderVersion = 9,
    OlderEpoch = 10,
    Bootloader = 11,
    FlashLayout = 12,
    Busy = 13,
    Power = 14,
    OutputActive = 15,
    /// The running version has not confirmed itself yet.
    OnTrial = 16,
    /// Flash could not be read or written.
    Flash = 17,
    /// The length of the part does not fit.
    Part = 18,
    /// What arrived is not the image of the manifest.
    WrongImage = 19,
    /// There is no such release here, for example after a restart. Offer it again.
    NoOffer = 20,
}

impl Reason {
    const ALL: [Self; 20] = [
        Self::NoUpdates,
        Self::Manifest,
        Self::Signature,
        Self::Product,
        Self::BoardRevision,
        Self::Target,
        Self::Size,
        Self::SameVersion,
        Self::OlderVersion,
        Self::OlderEpoch,
        Self::Bootloader,
        Self::FlashLayout,
        Self::Busy,
        Self::Power,
        Self::OutputActive,
        Self::OnTrial,
        Self::Flash,
        Self::Part,
        Self::WrongImage,
        Self::NoOffer,
    ];
}

impl From<NotReady> for Reason {
    fn from(why: NotReady) -> Self {
        match why {
            NotReady::Busy => Self::Busy,
            NotReady::Power => Self::Power,
            NotReady::OutputActive => Self::OutputActive,
        }
    }
}

impl<E> From<Error<E>> for Reason {
    fn from(error: Error<E>) -> Self {
        match error {
            Error::Refused(refusal) => match refusal {
                Refusal::NoUpdates => Self::NoUpdates,
                Refusal::Manifest => Self::Manifest,
                Refusal::Signature => Self::Signature,
                Refusal::Product => Self::Product,
                Refusal::BoardRevision => Self::BoardRevision,
                Refusal::Target => Self::Target,
                Refusal::Size => Self::Size,
                Refusal::SameVersion => Self::SameVersion,
                Refusal::OlderVersion => Self::OlderVersion,
                Refusal::OlderEpoch => Self::OlderEpoch,
                Refusal::Bootloader => Self::Bootloader,
                Refusal::FlashLayout => Self::FlashLayout,
                Refusal::NotReady(why) => why.into(),
            },
            Error::Boot(auris_boot::Error::NotConfirmed) => Self::OnTrial,
            Error::Boot(_) => Self::Flash,
            Error::Offset(_) | Error::Length => Self::Part,
            Error::WrongImage => Self::WrongImage,
        }
    }
}

impl<'a> Request<'a> {
    pub fn kind(&self) -> u8 {
        match self {
            Self::Hello => 1,
            Self::Offer { .. } => 2,
            Self::Part { .. } => 3,
            Self::Finish { .. } => 4,
        }
    }

    pub fn write(&self, to: &mut Writer) {
        match self {
            Self::Hello => {}
            Self::Offer {
                signature,
                manifest,
            } => {
                to.put(*signature);
                to.put(manifest);
            }
            Self::Part {
                release,
                offset,
                data,
            } => {
                to.put(&release.to_le_bytes());
                to.put(&offset.to_le_bytes());
                to.put(data);
            }
            Self::Finish { release } => to.put(&release.to_le_bytes()),
        }
    }

    pub fn read(frame: &Frame<'a>) -> Option<Self> {
        let mut message = Reader(frame.message);
        let request = match frame.kind {
            1 => Self::Hello,
            2 => Self::Offer {
                signature: message.0.first_chunk()?,
                manifest: {
                    let manifest = &message.0[size_of::<Signature>()..];
                    message.rest(manifest.len() <= MAX_MANIFEST)?;
                    manifest
                },
            },
            3 => Self::Part {
                release: message.number()?,
                offset: message.number()?,
                data: {
                    let length = message.0.len();
                    message.rest((1..=MAX_PART).contains(&length))?
                },
            },
            4 => Self::Finish {
                release: message.number()?,
            },
            _ => return None,
        };
        message.0.is_empty().then_some(request)
    }
}

impl<'a> Reply<'a> {
    pub fn kind(&self) -> u8 {
        match self {
            Self::Status { .. } => 129,
            Self::Ready { .. } => 130,
            Self::Done { .. } => 131,
            Self::Refused(_) => 132,
        }
    }

    pub fn write(&self, to: &mut Writer) {
        match self {
            Self::Status {
                version,
                state,
                product,
            } => {
                for number in version {
                    to.put(&number.to_le_bytes());
                }
                to.put(&[*state as u8]);
                to.put(product.as_bytes());
            }
            Self::Ready {
                release,
                next,
                part,
            } => {
                to.put(&release.to_le_bytes());
                to.put(&next.to_le_bytes());
                to.put(&part.to_le_bytes());
            }
            Self::Done { release } => to.put(&release.to_le_bytes()),
            Self::Refused(reason) => to.put(&[*reason as u8]),
        }
    }

    pub fn read(frame: &Frame<'a>) -> Option<Self> {
        let mut message = Reader(frame.message);
        let reply = match frame.kind {
            129 => Self::Status {
                version: [message.short()?, message.short()?, message.short()?],
                state: match message.take::<1>()? {
                    [0] => State::Good,
                    [1] => State::OnTrial,
                    [2] => State::Restarting,
                    _ => return None,
                },
                product: {
                    let length = message.0.len();
                    let text = message.rest(length <= MAX_PRODUCT)?;
                    // It goes to a terminal.
                    if !text.iter().all(u8::is_ascii_graphic) {
                        return None;
                    }
                    str::from_utf8(text).ok()?
                },
            },
            130 => Self::Ready {
                release: message.number()?,
                next: message.number()?,
                part: message.short()?,
            },
            131 => Self::Done {
                release: message.number()?,
            },
            132 => {
                let [reason] = message.take()?;
                let known = Reason::ALL.into_iter().find(|r| *r as u8 == reason);
                Self::Refused(known?)
            }
            _ => return None,
        };
        message.0.is_empty().then_some(reply)
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (taken, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(*taken)
    }

    fn number(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }

    fn short(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }

    /// Everything that is left, if it is `allowed`.
    fn rest(&mut self, allowed: bool) -> Option<&'a [u8]> {
        allowed.then(|| core::mem::take(&mut self.0))
    }
}
