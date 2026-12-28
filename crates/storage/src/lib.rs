//! Settings and pairing keys in flash. The same on every processor: a port supplies
//! [`Flash`], and the program says where the region is.
//!
//! ```no_run
//! # fn f<F: auris_boot::Flash>(flash: &mut F) -> Result<(), auris_storage::Error<F::Error>> {
//! use auris_storage::{Key, Layout, Owner, Storage};
//!
//! const APP: Owner = Owner::new(1, 1);
//! const VOLUME: Key = Key::setting(APP, 1, 4);
//!
//! let region = auris_boot::Region::new(0x1E_0000, 0x1F_0000);
//! let mut storage = Storage::open(flash, &Layout::new(region, 0x1000))?;
//! storage.set(flash, &VOLUME, &[7])?;
//! let mut buf = [0; 4];
//! assert_eq!(storage.get(flash, &VOLUME, &mut buf)?, Some(&[7][..]));
//! # Ok(())
//! # }
//! ```
//!
//! Each call leaves either the old or the new state behind if the power goes, never a mix.
//! [`Storage::open`] finishes what was interrupted. If a call returns an error of the flash,
//! the next start finds one of the two as well, but the call cannot say which. The next change
//! first repairs that, with a rewrite.
//!
//! Use one `Storage` for a region, and let only one thread at a time have it.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod log;
mod record;

use auris_boot::{Flash, Region};
use log::{Log, VERSION};

/// The most bytes that a value can have.
pub const MAX_VALUE: usize = 256;
/// The most keys of each [`Kind`]. Each owner uses one of them for its version.
pub const MAX_KEYS: usize = 64;
/// The numbers of owners from here on belong to the system. Their values have room of their own, so
/// a program that fills the store does not lock them out: [`SYSTEM_KEYS`] and [`SYSTEM_ROOM`].
pub const SYSTEM_OWNERS: u16 = 0xFF00;
/// The most keys of all system owners together in each [`Kind`], with one for the version of each. The
/// pairing keys need most: a version and four phones, and the mark of [`Storage::has_lost`].
pub const SYSTEM_KEYS: usize = 6;
/// The most bytes in flash that these take. In a small area, at most the quarter that programs leave
/// free.
pub const SYSTEM_ROOM: usize = 32 + 4 * 112 + 16;

/// What a value belongs to. The two are in separate sectors, so clearing one never touches
/// the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Setting,
    /// Secrets of paired devices. A value that is replaced or removed is erased from flash
    /// before the call returns, or by the next `open` if the power goes. That costs an erase
    /// of two sectors each time, so nothing that changes often belongs here.
    Pairing,
}

/// The part of the program that a key belongs to, and the version of how it keeps its values.
///
/// Values can only be used with the version that wrote them. New firmware on trial reads and
/// writes with the old version, so the old firmware still understands everything if it
/// returns. After the new one is confirmed, it calls [`Storage::migrate`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Owner {
    pub id: u16,
    pub version: u16,
}

impl Owner {
    pub const fn new(id: u16, version: u16) -> Self {
        Self { id, version }
    }
}

/// Names one value. Meant to be a constant of its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    kind: Kind,
    owner: Owner,
    id: u16,
    limit: usize,
}

impl Key {
    /// `id` is the owner's own number for it, and `limit` the most bytes it may hold.
    pub const fn setting(owner: Owner, id: u16, limit: usize) -> Self {
        Self::new(Kind::Setting, owner, id, limit)
    }

    /// As [`Key::setting`], for a secret of a paired device.
    pub const fn pairing(owner: Owner, id: u16, limit: usize) -> Self {
        Self::new(Kind::Pairing, owner, id, limit)
    }

    const fn new(kind: Kind, owner: Owner, id: u16, limit: usize) -> Self {
        assert!(id != VERSION, "this number is taken");
        assert!(limit <= MAX_VALUE, "a value cannot be that long");
        Self {
            kind,
            owner,
            id,
            limit,
        }
    }
}

/// Sectors next to each other. Half of them hold records, the other half is empty for the
/// next rewrite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    start: u32,
    sectors: u32,
    sector_size: u32,
}

impl Area {
    pub const fn new(start: u32, sectors: u32, sector_size: u32) -> Self {
        assert!(sectors >= 2 && sectors.is_multiple_of(2));
        assert!(sector_size.is_multiple_of(256));
        assert!(sectors / 2 * sector_size <= 0x1_0000);
        Self {
            start,
            sectors,
            sector_size,
        }
    }

    fn bank(&self, number: u32) -> u32 {
        self.start + number * self.sectors / 2 * self.sector_size
    }

    fn bank_size(&self) -> usize {
        (self.sectors / 2 * self.sector_size) as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub settings: Area,
    /// Without it, there are only settings, and every call for pairing keys is refused.
    pub pairing: Option<Area>,
}

impl Layout {
    /// 16 or 8 sectors: the last quarter is for pairing keys, and the rest for settings. Or two
    /// sectors, which have room only for settings. Another split would lose what devices already
    /// hold.
    ///
    /// # Panics
    /// For any other region. In a constant, that stops the build.
    pub const fn new(region: Region, sector_size: u32) -> Self {
        assert!(region.size().is_multiple_of(sector_size));
        let (settings, pairing) = match region.size() / sector_size {
            16 => (12, 4),
            8 => (6, 2),
            2 => (2, 0),
            _ => panic!("settings take 2, 8 or 16 sectors"),
        };
        Self {
            settings: Area::new(region.start, settings, sector_size),
            pairing: match pairing {
                0 => None,
                _ => Some(Area::new(
                    region.start + settings * sector_size,
                    pairing,
                    sector_size,
                )),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error<E> {
    Flash(E),
    /// Flash did not keep what was written, or did not erase.
    NotKept,
    /// The value is longer than its key allows.
    TooLong,
    /// The value that is stored does not fit into the buffer.
    BufferTooSmall,
    /// There is no room, also not after a rewrite. Nothing changed.
    Full,
    /// This device has no place for pairing keys, see [`Layout::pairing`].
    NoPairing,
    /// There are already [`MAX_KEYS`], or [`SYSTEM_KEYS`] of the system.
    TooManyKeys,
    /// The value was stored, but it changed in flash since. `set` and `remove` still work. If
    /// it is the version of the owner, only `clear` and `clear_owner` do.
    Damaged,
    /// The values of this owner have this version, not that of the key.
    OtherVersion(u16),
    /// Another Auris keeps its records here in a way that this one does not know. Nothing was
    /// changed.
    OtherFormat,
}

impl<E> From<E> for Error<E> {
    fn from(e: E) -> Self {
        Error::Flash(e)
    }
}

/// Knows where all values are. It takes about 1 KiB, and its calls about 3 KiB of stack on the
/// ESP32.
pub struct Storage {
    settings: Log,
    pairing: Option<Log>,
}

impl Storage {
    /// Finds all values. Prepares a new or damaged region, which erases it.
    pub fn open<F: Flash>(flash: &mut F, layout: &Layout) -> Result<Self, Error<F::Error>> {
        Ok(Self {
            settings: Log::open(flash, layout.settings, false)?,
            pairing: match layout.pairing {
                Some(area) => Some(Log::open(flash, area, true)?),
                None => None,
            },
        })
    }

    fn log<E>(&self, kind: Kind) -> Result<&Log, Error<E>> {
        match kind {
            Kind::Setting => Ok(&self.settings),
            Kind::Pairing => self.pairing.as_ref().ok_or(Error::NoPairing),
        }
    }

    fn log_mut<E>(&mut self, kind: Kind) -> Result<&mut Log, Error<E>> {
        match kind {
            Kind::Setting => Ok(&mut self.settings),
            Kind::Pairing => self.pairing.as_mut().ok_or(Error::NoPairing),
        }
    }

    /// Whether `open` found nothing that it could use: the device is new, or the area was
    /// destroyed. Always so for pairing keys without a place.
    pub fn was_empty(&self, kind: Kind) -> bool {
        self.log::<()>(kind).map_or(true, |log| log.empty)
    }

    /// Whether `open` found a finished record whose key cannot be read any more. That key now
    /// has an older value or none. Damage to a value alone is an error of [`Storage::get`].
    pub fn was_damaged(&self, kind: Kind) -> bool {
        self.log::<()>(kind).is_ok_and(|log| log.damaged)
    }

    /// Whether damage has taken a value of this kind, or brought back an older one, since the last
    /// [`Storage::clear`]. A key without a value may have had one then. It stays so through restarts
    /// and rewrites, and also counts an area that had to be prepared again although something was in
    /// it. Damage to a value alone is an error of [`Storage::get`].
    pub fn has_lost(&self, kind: Kind) -> bool {
        self.log::<()>(kind).is_ok_and(|log| log.lost)
    }

    /// Reads a value into `buf` and returns the part that it fills.
    pub fn get<'a, F: Flash>(
        &self,
        flash: &mut F,
        key: &Key,
        buf: &'a mut [u8],
    ) -> Result<Option<&'a [u8]>, Error<F::Error>> {
        let log = self.log(key.kind)?;
        log.check_version(flash, key.owner)?;
        let length = log.read(flash, key.owner.id, key.id, buf)?;
        Ok(length.map(|n| &buf[..n]))
    }

    /// Stores a value. The same value again does not write anything.
    pub fn set<F: Flash>(
        &mut self,
        flash: &mut F,
        key: &Key,
        value: &[u8],
    ) -> Result<(), Error<F::Error>> {
        let &Key { owner, id, .. } = key;
        if value.len() > key.limit {
            return Err(Error::TooLong);
        }
        self.log_mut(key.kind)?.settle(flash)?;
        match self.get(flash, key, &mut [0; MAX_VALUE]) {
            Ok(Some(old)) if old == value => return Ok(()),
            // A damaged version is not a damaged value: the others would be misread.
            Err(Error::Damaged) => self.log(key.kind)?.check_version(flash, owner)?,
            other => drop(other?),
        }
        let log = self.log_mut(key.kind)?;
        let room = log.has_room(owner.id, id, value.len())?;
        let erase_old = key.kind == Kind::Pairing && log.has(owner.id, id);
        if room && !erase_old {
            log.put(flash, owner, id, value)
        } else {
            log.rewrite(
                flash,
                |e| !e.is(owner.id, id),
                |_, new, flash| new.put(flash, owner, id, value),
            )
        }
    }

    /// Removes a value. It is no error if there is none.
    pub fn remove<F: Flash>(&mut self, flash: &mut F, key: &Key) -> Result<(), Error<F::Error>> {
        let (owner, id) = (key.owner.id, key.id);
        let log = self.log_mut(key.kind)?;
        log.settle(flash)?;
        log.check_version(flash, key.owner)?;
        if !log.has(owner, id) {
            Ok(())
        } else if key.kind == Kind::Pairing {
            log.rewrite(flash, |e| !e.is(owner, id), |_, _, _| Ok(()))
        } else {
            log.remove(flash, owner, id)
        }
    }

    /// As [`Storage::remove`], but always erases the value from flash, also a setting. So damage cannot
    /// bring it back. Each call costs an erase.
    pub fn erase<F: Flash>(&mut self, flash: &mut F, key: &Key) -> Result<(), Error<F::Error>> {
        let log = self.log_mut(key.kind)?;
        log.check_version(flash, key.owner)?;
        log.rewrite(flash, |e| !e.is(key.owner.id, key.id), |_, _, _| Ok(()))
    }

    /// Removes all values of one kind at once, of any version, and erases them from flash.
    pub fn clear<F: Flash>(&mut self, flash: &mut F, kind: Kind) -> Result<(), Error<F::Error>> {
        self.log_mut(kind)?
            .rewrite(flash, |_| false, |_, _, _| Ok(()))
    }

    /// As [`Storage::clear`], but only the values of the owner with this number. The next one
    /// it stores may have any version.
    pub fn clear_owner<F: Flash>(
        &mut self,
        flash: &mut F,
        kind: Kind,
        owner: u16,
    ) -> Result<(), Error<F::Error>> {
        self.log_mut(kind)?
            .rewrite(flash, |e| e.owner != owner, |_, _, _| Ok(()))
    }

    /// The version of an owner's values, or `None` if it has none.
    pub fn version<F: Flash>(
        &self,
        flash: &mut F,
        kind: Kind,
        owner: u16,
    ) -> Result<Option<u16>, Error<F::Error>> {
        self.log(kind)?.version(flash, owner)
    }

    /// Moves an owner's values to a new version. Does nothing if they have it already, or if
    /// there are none, so firmware can call it at each start.
    ///
    /// **Only confirmed firmware may call this**, after `auris_boot::confirm`. The old
    /// firmware cannot use the values any more.
    ///
    /// `convert` reads old values and stores new ones. Values that it does not store are
    /// dropped. Everything counts at once when it is done: until then, and if it fails, all
    /// old values stay.
    pub fn migrate<F: Flash>(
        &mut self,
        flash: &mut F,
        kind: Kind,
        from: Owner,
        to: Owner,
        convert: impl FnOnce(&mut Migration<F>) -> Result<(), Error<F::Error>>,
    ) -> Result<(), Error<F::Error>> {
        assert_eq!(from.id, to.id, "a migration has one owner");
        let log = self.log_mut(kind)?;
        log.settle(flash)?;
        match log.version(flash, from.id)? {
            None => return Ok(()),
            Some(version) if version == to.version => return Ok(()),
            Some(version) if version != from.version => return Err(Error::OtherVersion(version)),
            Some(_) => {}
        }
        log.rewrite(
            flash,
            |e| e.owner != from.id,
            |old, new, flash| {
                convert(&mut Migration {
                    flash,
                    old,
                    new,
                    kind,
                    from,
                    to,
                })
            },
        )
    }
}

/// The values of one owner while [`Storage::migrate`] runs.
pub struct Migration<'a, F> {
    flash: &'a mut F,
    old: &'a Log,
    new: &'a mut Log,
    kind: Kind,
    from: Owner,
    to: Owner,
}

impl<F: Flash> Migration<'_, F> {
    /// Reads an old value, with a key of the old version.
    pub fn get<'a>(
        &mut self,
        key: &Key,
        buf: &'a mut [u8],
    ) -> Result<Option<&'a [u8]>, Error<F::Error>> {
        self.check(key, self.from)?;
        let length = self.old.read(self.flash, key.owner.id, key.id, buf)?;
        Ok(length.map(|n| &buf[..n]))
    }

    /// Stores a value, with a key of the new version.
    pub fn set(&mut self, key: &Key, value: &[u8]) -> Result<(), Error<F::Error>> {
        self.check(key, self.to)?;
        if value.len() > key.limit {
            return Err(Error::TooLong);
        }
        if !self.new.has_room(key.owner.id, key.id, value.len())? {
            return Err(Error::Full);
        }
        self.new.put(self.flash, key.owner, key.id, value)
    }

    fn check(&self, key: &Key, owner: Owner) -> Result<(), Error<F::Error>> {
        assert_eq!(
            (key.kind, key.owner.id),
            (self.kind, owner.id),
            "this key is not part of the migration"
        );
        if key.owner == owner {
            Ok(())
        } else {
            Err(Error::OtherVersion(owner.version))
        }
    }
}
