//! What is in flash. The settings hold the count of tries and the name, and the pairing keys one
//! record for each phone.

use core::{fmt, ops::Range};

use auris_boot::Flash;
use auris_storage::{Error, Key, Kind, Owner, SYSTEM_OWNERS, Storage};
use zeroize::Zeroize;

use crate::{Refusal, secret::apart};

/// The most phones that a device knows.
pub const PHONES: usize = 4;
/// The most bytes of a name.
pub const NAME_MAX: usize = 32;

const CONNECT: Owner = Owner::new(SYSTEM_OWNERS + 2, 1);
const COUNT: Key = Key::setting(CONNECT, 1, 1);
const NAME: Key = Key::setting(CONNECT, 2, NAME_MAX);
/// Stands in place of the name while a factory reset runs. No text has this byte.
const RESETTING: [u8; 1] = [0xFF];

/// Role, ID, key, and the Bluetooth keys and address.
const RECORD: usize = 1 + 16 + 32 + 40;

/// Where the address of the phone is in its Bluetooth keys, with its kind in front: see `Key` of `auris::bluetooth`.
const ADDRESS: Range<usize> = 1..8;

/// Stands in the byte of the role once `Proved::replace_bond` has changed the Bluetooth keys. A new proof of the
/// label code writes a record without it.
const REPLACED: u8 = 0x80;

const fn place(number: usize) -> Key {
    Key::pairing(CONNECT, number as u16 + 1, RECORD)
}

/// What a phone may do. A phone without a proof has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    User = 1,
    Owner = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhoneId(pub [u8; 16]);

/// A phone that the device knows.
#[derive(Clone, PartialEq, Eq)]
pub struct Phone {
    pub role: Role,
    pub id: PhoneId,
    pub key: [u8; 32],
    pub bond: [u8; 40],
}

/// Without its keys, so that they never get into a log.
impl fmt::Debug for Phone {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Phone({:?})", self.role)
    }
}

impl Phone {
    fn read(record: &[u8]) -> Option<Self> {
        let record: &[u8; RECORD] = record.try_into().ok()?;
        let role = match record[0] & !REPLACED {
            1 => Role::User,
            2 => Role::Owner,
            _ => return None,
        };
        let (id, rest) = record[1..].split_first_chunk()?;
        let (key, bond) = rest.split_first_chunk()?;
        Some(Self {
            role,
            id: PhoneId(*id),
            key: *key,
            bond: bond.try_into().ok()?,
        })
    }

    /// Whether these Bluetooth keys are for the same address. It is no secret.
    pub(crate) fn has_address(&self, bond: &[u8; 40]) -> bool {
        self.bond[ADDRESS] == bond[ADDRESS]
    }

    /// One record, so a power cut leaves the whole phone or none.
    pub(crate) fn store<F: Flash>(
        &self,
        storage: &mut Storage,
        flash: &mut F,
        number: usize,
    ) -> Result<(), Error<F::Error>> {
        self.write(storage, flash, number, 0)
    }

    /// The same, and remembers that its Bluetooth keys came without the label code.
    pub(crate) fn store_replaced<F: Flash>(
        &self,
        storage: &mut Storage,
        flash: &mut F,
        number: usize,
    ) -> Result<(), Error<F::Error>> {
        self.write(storage, flash, number, REPLACED)
    }

    fn write<F: Flash>(
        &self,
        storage: &mut Storage,
        flash: &mut F,
        number: usize,
        mark: u8,
    ) -> Result<(), Error<F::Error>> {
        let mut record = [0; RECORD];
        record[0] = self.role as u8 | mark;
        record[1..17].copy_from_slice(&self.id.0);
        record[17..49].copy_from_slice(&self.key);
        record[49..].copy_from_slice(&self.bond);
        storage.set(flash, &place(number), &record)
    }
}

pub(crate) enum Place {
    Free,
    Taken(Phone),
    Damaged,
}

impl Place {
    pub fn phone(&self) -> Option<&Phone> {
        match self {
            Self::Taken(phone) => Some(phone),
            _ => None,
        }
    }
}

pub(crate) fn places<F: Flash>(
    storage: &Storage,
    flash: &mut F,
) -> Result<[Place; PHONES], Error<F::Error>> {
    let mut places = [const { Place::Free }; PHONES];
    for (number, to) in places.iter_mut().enumerate() {
        *to = match storage.get(flash, &place(number), &mut [0; RECORD]) {
            Ok(None) => Place::Free,
            Ok(Some(record)) => Phone::read(record).map_or(Place::Damaged, Place::Taken),
            Err(Error::Damaged) => Place::Damaged,
            Err(e) => return Err(e),
        };
    }
    Ok(places)
}

/// Whether the Bluetooth keys of this phone came without the label code. They may be those of a relay.
pub(crate) fn is_replaced<F: Flash>(
    storage: &Storage,
    flash: &mut F,
    number: usize,
) -> Result<bool, Error<F::Error>> {
    let mut record = [0; RECORD];
    let found = storage.get(flash, &place(number), &mut record);
    let is_replaced = found.map(|record| record.is_some_and(|record| record[0] & REPLACED != 0));
    record.zeroize();
    is_replaced
}

/// The phones that the device knows, for the proof with their key and for Bluetooth. One whose
/// record is damaged is left out. A wrong key counts as no try: nobody can guess one, and
/// strangers could lock out a new phone like that.
///
/// **They have the secret keys of all phones.** They are written to memory of the caller, so that this function leaves
/// no other copy. Each place is overwritten, and has `None` if no phone is there, or after an error.
///
/// When you are done, write `None` to each place, in the place where it is. That clears the keys. `drop` would move
/// them, and each move leaves a copy behind.
pub fn read_phones<F: Flash>(
    storage: &Storage,
    flash: &mut F,
    to: &mut [Option<Phone>; PHONES],
) -> Result<(), Error<F::Error>> {
    apart(|| {
        to.fill(None);
        for (to, place) in to.iter_mut().zip(places(storage, flash)?) {
            if let Place::Taken(phone) = place {
                *to = Some(phone);
            }
        }
        Ok(())
    })
}

pub(crate) fn forget<F: Flash>(
    storage: &mut Storage,
    flash: &mut F,
    number: usize,
) -> Result<(), Error<F::Error>> {
    storage.remove(flash, &place(number))
}

/// The tries since the last right code. Only settings that never had one count as 0: if damage may
/// have taken it, this is an error.
pub(crate) fn count<F: Flash>(storage: &Storage, flash: &mut F) -> Result<u8, Error<F::Error>> {
    if storage.has_lost(Kind::Setting) {
        return Err(Error::Damaged);
    }
    match storage.get(flash, &COUNT, &mut [0])? {
        None => Ok(0),
        Some(&[count]) => Ok(count),
        Some(_) => Err(Error::Damaged),
    }
}

pub(crate) fn set_count<F: Flash>(
    storage: &mut Storage,
    flash: &mut F,
    count: u8,
) -> Result<(), Error<F::Error>> {
    storage.set(flash, &COUNT, &[count])
}

/// The name that the owner gave the device.
pub fn name<'a, F: Flash>(
    storage: &Storage,
    flash: &mut F,
    buf: &'a mut [u8; NAME_MAX],
) -> Result<Option<&'a str>, Error<F::Error>> {
    let name = storage.get(flash, &NAME, buf)?;
    Ok(name.and_then(|name| core::str::from_utf8(name).ok()))
}

/// Stores the name. Only the owner may ask for that, which `crates/protocol` checks, and also the
/// length. It is refused while a factory reset is not finished, because the mark of the reset stands
/// in its place.
pub fn set_name<F: Flash>(storage: &mut Storage, flash: &mut F, name: &str) -> Result<(), Refusal> {
    let failed = |_| Refusal::Failed;
    if is_resetting(storage, flash).map_err(failed)? {
        return Err(Refusal::Failed);
    }
    storage.set(flash, &NAME, name.as_bytes()).map_err(failed)
}

pub(crate) fn mark_reset<F: Flash>(
    storage: &mut Storage,
    flash: &mut F,
) -> Result<(), Error<F::Error>> {
    storage.set(flash, &NAME, &RESETTING)
}

pub(crate) fn is_resetting<F: Flash>(
    storage: &Storage,
    flash: &mut F,
) -> Result<bool, Error<F::Error>> {
    match storage.get(flash, &NAME, &mut [0; NAME_MAX]) {
        Err(Error::Damaged) => Ok(false),
        name => Ok(name? == Some(&RESETTING)),
    }
}

/// Ends the reset. If the mark stayed in flash as removed, one wrong bit could bring it back, and the
/// next start would erase all phones.
pub(crate) fn erase_mark<F: Flash>(
    storage: &mut Storage,
    flash: &mut F,
) -> Result<(), Error<F::Error>> {
    storage.erase(flash, &NAME)
}
