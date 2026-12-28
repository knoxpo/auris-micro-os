//! Takes a new program over a cable when no slot can start.
//!
//! [`next`] is the only way in, and it reads nothing but flash. So a device with a good slot never
//! gets here, whatever arrives on the line.
//!
//! The computer sends one request and waits for its reply. If none comes, it sends the same one
//! again, which does no harm. The port puts messages into frames, and restarts the device if no
//! request comes for a while. Then the slots are checked again.
//!
//! | Kind | Request | Holds |
//! |---|---|---|
//! | 33 | Hello | Nothing |
//! | 34 | Begin | The image record, as in flash |
//! | 35 | Compare | Offset of a sector, 4 bytes. CRC-32 of the image in it, 4 bytes |
//! | 36 | Part | Offset, 4 bytes. Then bytes of the image, 4 to 1024 |
//! | 37 | Finish | Nothing |
//!
//! | Kind | Reply | Holds |
//! |---|---|---|
//! | 161 | Waiting | Number of the bootloader, target and longest image, 4 bytes each |
//! | 162 | Good | Nothing |
//! | 163 | Differs | Nothing |
//! | 164 | Starts | Nothing |
//! | 165 | Refused | Reason, 1 byte |
//!
//! Numbers have the lowest byte first.
//!
//! Only slot A is written, and nothing else. After a break, the computer begins again and compares
//! each sector with what is there, so it sends only what is missing. Nothing about that has to be
//! kept in flash. The record is written last, so half a program never starts.

use crate::{
    Choice, Error, Flash, IMAGE_RECORD_LEN, ImageRecord, Layout, RegionFlash, Slot, holds,
    record::crc32_add,
};

/// The most bytes of an image in one request.
pub const PART: usize = 1024;
/// The longest message of a request, and of a reply.
pub const MAX_REQUEST: usize = 4 + PART;
pub const MAX_REPLY: usize = 12;

/// What the bootloader does after [`choose`](crate::choose).
#[derive(Debug, PartialEq, Eq)]
pub enum Next<E> {
    Start(Choice),
    /// Every slot was read, and none holds a program that may start.
    Recover,
    /// Flash could not be read or written, so nobody knows what the slots hold. Restart and look
    /// again, and never write.
    Retry(Error<E>),
}

pub fn next<E>(chosen: Result<Choice, Error<E>>) -> Next<E> {
    match chosen {
        Ok(choice) => Next::Start(choice),
        Err(Error::NothingToStart) => Next::Recover,
        Err(e) => Next::Retry(e),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request<'a> {
    /// Is a bootloader waiting?
    Hello,
    /// Take this program. Whatever was in the slot counts no more.
    Begin(ImageRecord),
    /// Is this sector of the image there already?
    Compare { offset: u32, crc: u32 },
    /// The first part of a sector erases it.
    Part { offset: u32, data: &'a [u8] },
    /// Everything is there. Check it and start it.
    Finish,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Waiting {
        bootloader: u32,
        target: u32,
        max_image: u32,
    },
    Good,
    Differs,
    /// The program is complete and was checked. This is the last reply.
    Starts,
    Refused(Reason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Reason {
    /// The record is damaged, or its length is not a multiple of 4.
    Record = 1,
    /// The image is for another chip or profile.
    Target = 2,
    TooLarge = 3,
    /// There was no Begin since the last restart.
    NotBegun = 4,
    /// The part does not fit into the image or into one sector.
    Part = 5,
    /// Flash could not be read, or did not keep what was written.
    Flash = 6,
    /// The slot does not hold the image of the record, or not a program that can be loaded.
    WrongImage = 7,
    /// Signed start is on, and the program is not signed with the key of the bootloader.
    NotSigned = 8,
}

impl<'a> Request<'a> {
    pub fn kind(&self) -> u8 {
        match self {
            Self::Hello => 33,
            Self::Begin(_) => 34,
            Self::Compare { .. } => 35,
            Self::Part { .. } => 36,
            Self::Finish => 37,
        }
    }

    /// Hands out the message in pieces.
    pub fn write(&self, put: &mut dyn FnMut(&[u8])) {
        match self {
            Self::Hello | Self::Finish => {}
            Self::Begin(image) => put(&image.to_bytes()),
            Self::Compare { offset, crc } => {
                put(&offset.to_le_bytes());
                put(&crc.to_le_bytes());
            }
            Self::Part { offset, data } => {
                put(&offset.to_le_bytes());
                put(data);
            }
        }
    }

    /// None if this is no request of recovery. A damaged record is one, to get an answer.
    fn read(kind: u8, message: &'a [u8]) -> Option<Result<Self, Reason>> {
        Some(Ok(match (kind, message) {
            (33, []) => Self::Hello,
            (34, _) => {
                let bytes: &[u8; IMAGE_RECORD_LEN] = message.try_into().ok()?;
                match ImageRecord::from_bytes(bytes) {
                    Some(image) => Self::Begin(image),
                    None => return Some(Err(Reason::Record)),
                }
            }
            (35, _) => {
                let (offset, crc) = message.split_first_chunk()?;
                Self::Compare {
                    offset: u32::from_le_bytes(*offset),
                    crc: u32::from_le_bytes(crc.try_into().ok()?),
                }
            }
            (36, _) => {
                let (offset, data) = message.split_first_chunk()?;
                Self::Part {
                    offset: u32::from_le_bytes(*offset),
                    data,
                }
            }
            (37, []) => Self::Finish,
            _ => return None,
        }))
    }
}

impl Reply {
    pub fn kind(&self) -> u8 {
        match self {
            Self::Waiting { .. } => 161,
            Self::Good => 162,
            Self::Differs => 163,
            Self::Starts => 164,
            Self::Refused(_) => 165,
        }
    }

    /// Hands out the message in pieces.
    pub fn write(&self, put: &mut dyn FnMut(&[u8])) {
        match self {
            Self::Waiting {
                bootloader,
                target,
                max_image,
            } => {
                for number in [bootloader, target, max_image] {
                    put(&number.to_le_bytes());
                }
            }
            Self::Refused(reason) => put(&[*reason as u8]),
            Self::Good | Self::Differs | Self::Starts => {}
        }
    }

    pub fn read(kind: u8, message: &[u8]) -> Option<Self> {
        Some(match (kind, message) {
            (161, _) => {
                let (numbers, []) = message.as_chunks() else {
                    return None;
                };
                let &[bootloader, target, max_image] = numbers else {
                    return None;
                };
                Self::Waiting {
                    bootloader: u32::from_le_bytes(bootloader),
                    target: u32::from_le_bytes(target),
                    max_image: u32::from_le_bytes(max_image),
                }
            }
            (162, []) => Self::Good,
            (163, []) => Self::Differs,
            (164, []) => Self::Starts,
            (165, &[reason]) => Self::Refused(match reason {
                1 => Reason::Record,
                2 => Reason::Target,
                3 => Reason::TooLarge,
                4 => Reason::NotBegun,
                5 => Reason::Part,
                6 => Reason::Flash,
                7 => Reason::WrongImage,
                8 => Reason::NotSigned,
                _ => return None,
            }),
            _ => return None,
        })
    }
}

/// The device's side, from one restart to the next.
pub struct Recovery {
    layout: Layout,
    /// The bootloader's number, which the computer shows.
    bootloader: u32,
    image: Option<ImageRecord>,
}

impl Recovery {
    pub fn new(layout: &Layout, bootloader: u32) -> Self {
        Self {
            layout: *layout,
            bootloader,
            image: None,
        }
    }

    /// Does what a message asks for. None if it is not a request, and then it must not count as a
    /// sign of a computer either. After [`Reply::Starts`], call [`choose`](crate::choose) again.
    ///
    /// One call erases one sector at most.
    pub fn answer<F: Flash>(&mut self, flash: &mut F, kind: u8, message: &[u8]) -> Option<Reply> {
        let request = Request::read(kind, message)?;
        let reply = request.and_then(|request| self.handle(flash, request));
        Some(reply.unwrap_or_else(Reply::Refused))
    }

    fn handle<F: Flash>(&mut self, flash: &mut F, request: Request) -> Result<Reply, Reason> {
        let layout = &self.layout;
        let (start, sector) = (layout.slot_a, layout.sector_size);
        let image = self.image.ok_or(Reason::NotBegun);
        match request {
            Request::Hello => Ok(Reply::Waiting {
                bootloader: self.bootloader,
                target: layout.target,
                max_image: layout.max_image(),
            }),
            Request::Begin(image) => {
                if image.target != layout.target {
                    return Err(Reason::Target);
                }
                if image.length > layout.max_image() {
                    return Err(Reason::TooLarge);
                }
                if image.length == 0 || !image.length.is_multiple_of(4) {
                    return Err(Reason::Record);
                }
                // The old record goes first, so it can never vouch for the new image.
                write(flash, layout, layout.image_record(Slot::A), true, &[])?;
                self.image = Some(image);
                Ok(Reply::Good)
            }
            Request::Compare { offset, crc } => {
                let length = image?.length;
                if !offset.is_multiple_of(sector) || offset >= length {
                    return Err(Reason::Part);
                }
                let there = crc_flash(flash, start + offset, sector.min(length - offset))
                    .map_err(|_| Reason::Flash)?;
                Ok(if there == crc {
                    Reply::Good
                } else {
                    Reply::Differs
                })
            }
            Request::Part { offset, data } => {
                let left = image?.length.checked_sub(offset).ok_or(Reason::Part)?;
                let room = left.min(sector - offset % sector).min(PART as u32);
                if data.is_empty()
                    || data.len() > room as usize
                    || !data.len().is_multiple_of(4)
                    || !offset.is_multiple_of(4)
                {
                    return Err(Reason::Part);
                }
                let first = offset.is_multiple_of(sector);
                write(flash, layout, start + offset, first, data)?;
                Ok(Reply::Good)
            }
            Request::Finish => {
                let image = image?;
                #[cfg(feature = "signed-start")]
                if !crate::signed::is_signed(flash, start, &image).map_err(|_| Reason::Flash)? {
                    return Err(Reason::NotSigned);
                }
                if !holds(flash, layout, Slot::A, &image).map_err(|_| Reason::Flash)? {
                    return Err(Reason::WrongImage);
                }
                let record = layout.image_record(Slot::A);
                write(flash, layout, record, false, &image.to_bytes())?;
                Ok(Reply::Starts)
            }
        }
    }
}

/// The only way in which recovery changes flash. It cannot leave slot A, and reads back what it
/// wrote.
fn write<F: Flash>(
    flash: &mut F,
    layout: &Layout,
    at: u32,
    erase: bool,
    data: &[u8],
) -> Result<(), Reason> {
    let slot = layout.slot_region(Slot::A);
    let mut slot = RegionFlash::new(flash, slot, layout.sector_size, || ());
    if erase {
        slot.erase_sector(at).map_err(|_| Reason::Flash)?;
    }
    slot.program(at, data).map_err(|_| Reason::Flash)
}

fn crc_flash<F: Flash>(flash: &mut F, offset: u32, length: u32) -> Result<u32, F::Error> {
    let mut crc = u32::MAX;
    let mut chunk = [0; 256];
    for at in (0..length).step_by(chunk.len()) {
        let part = &mut chunk[..(length - at).min(256) as usize];
        flash.read(offset + at, part)?;
        crc = crc32_add(crc, part);
    }
    Ok(!crc)
}
