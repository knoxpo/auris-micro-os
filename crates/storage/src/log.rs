//! One area of flash. Its two halves, the banks, take turns: records are added to one bank
//! until it is full, then what still counts is copied to the other one.

use auris_boot::Flash;

use crate::{
    Area, Error, MAX_KEYS, Owner, SYSTEM_KEYS, SYSTEM_OWNERS, SYSTEM_ROOM,
    record::{
        BANK_HEADER, Bank, DONE, ERASED, GRAIN, Header, RECORD_MAX, STARTED_AT, VALID_AT, is_done,
        is_intact, place, size, valid,
    },
};

/// The version of an owner's settings is kept like a value, under this number.
pub const VERSION: u16 = u16::MAX;
const VERSION_LEN: usize = 2;
/// Places for keys that were removed and that damage brings back. Without them, one wrong bit
/// in a full list would lose another key.
const SPARE_KEYS: usize = 8;

/// Where the newest value of a key is.
#[derive(Clone, Copy)]
pub struct Entry {
    pub owner: u16,
    pub id: u16,
    at: u16,
    length: u16,
}

impl Entry {
    const EMPTY: Self = Self {
        owner: 0,
        id: 0,
        at: 0,
        length: 0,
    };

    /// A record without a value that says that damage has taken something. An Auris that does not
    /// know it keeps it like any other.
    const LOST: Self = Self {
        owner: SYSTEM_OWNERS,
        id: 1,
        ..Self::EMPTY
    };

    pub fn is(&self, owner: u16, id: u16) -> bool {
        (self.owner, self.id) == (owner, id)
    }

    fn size(&self) -> usize {
        size(self.length.into())
    }
}

pub struct Log {
    area: Area,
    bank: u32,
    sequence: u32,
    /// Everything from here to the end of the bank is erased.
    end: usize,
    entries: [Entry; MAX_KEYS + SYSTEM_KEYS + SPARE_KEYS],
    count: usize,
    /// A call failed, so flash may hold more than this list says: a record or a whole bank that
    /// would count at the next start, or a value that should be erased.
    unsure: bool,
    pub damaged: bool,
    pub empty: bool,
    pub lost: bool,
}

impl Log {
    /// Finds the records, and finishes what a power cut interrupted. With `tidy`, nothing that
    /// was replaced or removed stays in flash.
    pub fn open<F: Flash>(flash: &mut F, area: Area, tidy: bool) -> Result<Self, Error<F::Error>> {
        let banks = [bank(flash, area, 0)?, bank(flash, area, 1)?];
        let newest = match banks {
            [Bank::OtherFormat, _] | [_, Bank::OtherFormat] => return Err(Error::OtherFormat),
            [Bank::Valid { sequence: a }, Bank::Valid { sequence: b }] => {
                // The number may wrap.
                Some(if (b.wrapping_sub(a) as i32) > 0 {
                    (1, b)
                } else {
                    (0, a)
                })
            }
            [Bank::Valid { sequence }, _] => Some((0, sequence)),
            [_, Bank::Valid { sequence }] => Some((1, sequence)),
            _ => None,
        };
        let Some((number, sequence)) = newest else {
            // Preparing a new area writes only headers, also if the power goes. So anything behind them
            // was here before. It is erased last, because only it says so until the mark counts.
            let used =
                |f: &mut F, n| Ok::<_, F::Error>(first_used(f, area, n, BANK_HEADER)?.is_some());
            let used = [used(flash, 0)?, used(flash, 1)?];
            let mut log = Self::new(area, u32::from(used[0] && !used[1]), 1);
            log.empty = true;
            log.lost = used[0] || used[1];
            log.begin(flash)?;
            log.mark_loss(flash)?;
            log.publish(flash)?;
            clean(flash, area, log.bank ^ 1)?;
            return Ok(log);
        };
        clean(flash, area, number ^ 1)?;
        let mut log = Self::new(area, number, sequence);
        let leftovers = log.scan(flash)?;
        if tidy && leftovers {
            log.rewrite(flash, |_| true, |_, _, _| Ok(()))?;
        }
        Ok(log)
    }

    fn new(area: Area, bank: u32, sequence: u32) -> Self {
        Self {
            area,
            bank,
            sequence,
            end: BANK_HEADER,
            entries: [Entry::EMPTY; MAX_KEYS + SYSTEM_KEYS + SPARE_KEYS],
            count: 0,
            unsure: false,
            damaged: false,
            empty: false,
            lost: false,
        }
    }

    fn offset(&self) -> u32 {
        self.area.bank(self.bank)
    }

    /// Reads all records. Returns whether there is anything besides the values that count.
    fn scan<F: Flash>(&mut self, flash: &mut F) -> Result<bool, Error<F::Error>> {
        let mut leftovers = false;
        while let Some(at) = first_used(flash, self.area, self.bank, self.end)? {
            let mut b = [0; GRAIN];
            flash.read(self.offset() + at as u32, &mut b)?;
            let header = Header::decode(&b, self.sequence, at as u32)
                .filter(|h| at + h.size() <= self.area.bank_size());
            let Some(header) = header else {
                // Cut while its first part was written, so nothing follows that belongs to it.
                // But if it was finished once, it went bad later.
                self.damaged |= is_done(&b);
                leftovers = true;
                self.end = at + GRAIN;
                continue;
            };
            self.end = at + header.size();
            if is_done(&b) {
                leftovers |= self.note(&header, at);
            } else {
                leftovers = true;
            }
        }
        self.lost = self.damaged || self.has(Entry::LOST.owner, Entry::LOST.id);
        Ok(leftovers)
    }

    /// Writes down that something was lost, unless it stands there already.
    fn mark_loss<F: Flash>(&mut self, flash: &mut F) -> Result<(), Error<F::Error>> {
        let Entry { owner, id, .. } = Entry::LOST;
        if self.lost && !self.has(owner, id) {
            self.append(flash, owner, id, Some(&[]))?;
        }
        Ok(())
    }

    /// Takes a finished record into the list. Returns whether it left something useless.
    fn note(&mut self, header: &Header, at: usize) -> bool {
        let old = self.find(header.owner, header.id);
        let Some(length) = header.length else {
            if let Some(index) = old {
                self.count -= 1;
                self.entries[index] = self.entries[self.count];
            }
            return true;
        };
        let index = old.unwrap_or(self.count);
        let Some(entry) = self.entries.get_mut(index) else {
            // Only much damage gets here. The other keys can still be used.
            self.damaged = true;
            return true;
        };
        *entry = Entry {
            owner: header.owner,
            id: header.id,
            at: at as u16,
            length,
        };
        self.count = self.count.max(index + 1);
        old.is_some()
    }

    fn entries(&self) -> &[Entry] {
        &self.entries[..self.count]
    }

    fn find(&self, owner: u16, id: u16) -> Option<usize> {
        self.entries().iter().position(|e| e.is(owner, id))
    }

    pub fn has(&self, owner: u16, id: u16) -> bool {
        self.find(owner, id).is_some()
    }

    /// Reads a value into `buf`, and returns its length.
    pub fn read<F: Flash>(
        &self,
        flash: &mut F,
        owner: u16,
        id: u16,
        buf: &mut [u8],
    ) -> Result<Option<usize>, Error<F::Error>> {
        let Some(index) = self.find(owner, id) else {
            return Ok(None);
        };
        let entry = self.entries[index];
        let length = usize::from(entry.length);
        let buf = buf.get_mut(..length).ok_or(Error::BufferTooSmall)?;
        let mut record = [0; RECORD_MAX];
        self.read_record(flash, &entry, &mut record)?;
        let header = record.first_chunk().and_then(|b| {
            let h = Header::decode(b, self.sequence, entry.at.into())?;
            Some((h.owner, h.id, h.length))
        });
        if header != Some((owner, id, Some(entry.length))) || !is_intact(&record, length) {
            return Err(Error::Damaged);
        }
        buf.copy_from_slice(&record[GRAIN..][..length]);
        Ok(Some(length))
    }

    fn read_record<F: Flash>(
        &self,
        flash: &mut F,
        entry: &Entry,
        record: &mut [u8; RECORD_MAX],
    ) -> Result<(), F::Error> {
        flash.read(
            self.offset() + u32::from(entry.at),
            &mut record[..entry.size()],
        )
    }

    /// The version of this owner's settings, or `None` if it has none here.
    pub fn version<F: Flash>(
        &self,
        flash: &mut F,
        owner: u16,
    ) -> Result<Option<u16>, Error<F::Error>> {
        let mut version = [0; VERSION_LEN];
        match self.read(flash, owner, VERSION, &mut version)? {
            Some(VERSION_LEN) => Ok(Some(u16::from_le_bytes(version))),
            // Its values cannot be read safely without their version.
            None if !self.entries().iter().any(|e| e.owner == owner) => Ok(None),
            _ => Err(Error::Damaged),
        }
    }

    pub fn check_version<F: Flash>(
        &self,
        flash: &mut F,
        owner: Owner,
    ) -> Result<(), Error<F::Error>> {
        match self.version(flash, owner.id)? {
            Some(version) if version != owner.version => Err(Error::OtherVersion(version)),
            _ => Ok(()),
        }
    }

    /// Whether a value fits behind the last record. If not, it fits after a rewrite. An error
    /// says that it would not fit then either.
    pub fn has_room<E>(&self, owner: u16, id: u16, length: usize) -> Result<bool, Error<E>> {
        // A quarter stays free for changes. A bank that is nearly full would be rewritten for
        // each of them, which wears it out.
        let all = self.area.bank_size() - BANK_HEADER;
        let program = all / 4 * 3;
        let system = owner >= SYSTEM_OWNERS;
        let (max_keys, max_live) = if system {
            (SYSTEM_KEYS, SYSTEM_ROOM.min(all - program))
        } else {
            (MAX_KEYS, program)
        };
        let others = self
            .entries()
            .iter()
            .filter(|e| (e.owner >= SYSTEM_OWNERS) == system && !e.is(owner, id));
        let mut count = others.clone().count() + 1;
        let mut add = size(length);
        if !self.has(owner, VERSION) {
            count += 1;
            add += size(VERSION_LEN);
        }
        if count > max_keys && !self.has(owner, id) {
            return Err(Error::TooManyKeys);
        }
        let live: usize = others.map(Entry::size).sum();
        if live + add > max_live {
            return Err(Error::Full);
        }
        Ok(self.end + add <= self.area.bank_size())
    }

    /// Adds a value, and before the first one of an owner also the version of its settings.
    pub fn put<F: Flash>(
        &mut self,
        flash: &mut F,
        owner: Owner,
        id: u16,
        value: &[u8],
    ) -> Result<(), Error<F::Error>> {
        if !self.has(owner.id, VERSION) {
            self.append(flash, owner.id, VERSION, Some(&owner.version.to_le_bytes()))?;
        }
        self.append(flash, owner.id, id, Some(value))
    }

    /// Adds a record, which says that the key was removed if there is no value.
    fn append<F: Flash>(
        &mut self,
        flash: &mut F,
        owner: u16,
        id: u16,
        value: Option<&[u8]>,
    ) -> Result<(), Error<F::Error>> {
        let mut record = [0; RECORD_MAX];
        let at = self.end as u32;
        let size = Header::encode(owner, id, value, self.sequence, at, &mut record);
        self.write(flash, &record, size)
    }

    /// Writes a record in three steps, each checked before the next begins.
    fn write<F: Flash>(
        &mut self,
        flash: &mut F,
        record: &[u8; RECORD_MAX],
        size: usize,
    ) -> Result<(), Error<F::Error>> {
        let at = self.end;
        if at + size > self.area.bank_size() {
            return Err(Error::Full);
        }
        // Whatever happens now, this place is used.
        self.end += size;
        self.unsure = true;
        let to = self.offset() + at as u32;
        let (first, value) = record[..size].split_at(GRAIN);
        program(flash, to, first)?;
        program(flash, to + GRAIN as u32, value)?;
        program(flash, to, &DONE)?;
        let header = record
            .first_chunk()
            .and_then(|b| Header::decode(b, self.sequence, at as u32));
        self.note(&header.ok_or(Error::NotKept)?, at);
        self.unsure = false;
        Ok(())
    }

    pub fn remove<F: Flash>(
        &mut self,
        flash: &mut F,
        owner: u16,
        id: u16,
    ) -> Result<(), Error<F::Error>> {
        if self.end + size(0) <= self.area.bank_size() {
            self.append(flash, owner, id, None)
        } else {
            self.rewrite(flash, |e| !e.is(owner, id), |_, _, _| Ok(()))
        }
    }

    /// After an error, brings flash back to what the list says. Each change begins with this, so
    /// that its success is not undone by what the error left behind.
    pub fn settle<F: Flash>(&mut self, flash: &mut F) -> Result<(), Error<F::Error>> {
        if self.unsure {
            self.rewrite(flash, |_| true, |_, _, _| Ok(()))?;
        }
        Ok(())
    }

    /// Moves to the other bank with the values that `keep` names and those that `add` puts
    /// there, and erases this one. All of it counts at once, with the last write. Before
    /// that, everything is as it was.
    pub fn rewrite<F: Flash>(
        &mut self,
        flash: &mut F,
        keep: impl Fn(&Entry) -> bool,
        add: impl FnOnce(&Log, &mut Log, &mut F) -> Result<(), Error<F::Error>>,
    ) -> Result<(), Error<F::Error>> {
        self.unsure = true;
        let mut new = Self::new(self.area, self.bank ^ 1, self.sequence.wrapping_add(1));
        new.damaged = self.damaged;
        new.empty = self.empty;
        new.lost = self.lost && keep(&Entry::LOST);
        new.begin(flash)?;
        let mut record = [0; RECORD_MAX];
        for entry in self.entries().iter().filter(|e| keep(e)) {
            self.read_record(flash, entry, &mut record)?;
            // The list knows better than flash which key this is. Damage is still seen then,
            // because the CRC covers the key too.
            Header::rename(&mut record, entry.owner, entry.id, entry.length);
            place(&mut record, new.sequence, new.end as u32);
            new.write(flash, &record, entry.size())?;
        }
        // The record that showed the damage is not copied.
        new.mark_loss(flash)?;
        add(self, &mut new, flash)?;
        if let Err(e) = new.publish(flash) {
            // Perhaps it is valid after all. Then it would win at the next start.
            wipe(flash, self.area, new.bank)?;
            return Err(e);
        }
        new.unsure = true;
        let old = core::mem::replace(self, new).bank;
        wipe(flash, self.area, old)?;
        self.unsure = false;
        Ok(())
    }

    /// Prepares an empty bank for records.
    fn begin<F: Flash>(&self, flash: &mut F) -> Result<(), Error<F::Error>> {
        clean(flash, self.area, self.bank)?;
        program(flash, self.offset() + STARTED_AT, &DONE)
    }

    /// Makes this bank the one that counts.
    fn publish<F: Flash>(&self, flash: &mut F) -> Result<(), Error<F::Error>> {
        program(flash, self.offset() + VALID_AT, &valid(self.sequence))
    }
}

fn bank<F: Flash>(flash: &mut F, area: Area, number: u32) -> Result<Bank, F::Error> {
    let mut header = [0; BANK_HEADER];
    flash.read(area.bank(number), &mut header)?;
    Ok(Bank::decode(&header))
}

/// Erases a bank, unless it is known to be empty.
fn clean<F: Flash>(flash: &mut F, area: Area, number: u32) -> Result<(), Error<F::Error>> {
    match bank(flash, area, number)? {
        Bank::Clean => Ok(()),
        _ => wipe(flash, area, number),
    }
}

/// Erases a bank, looks that nothing is left in it, and marks it. Without the mark it is
/// erased again, because an erase that was cut can look complete.
fn wipe<F: Flash>(flash: &mut F, area: Area, number: u32) -> Result<(), Error<F::Error>> {
    for sector in 0..area.sectors / 2 {
        flash.erase_sector(area.bank(number) + sector * area.sector_size)?;
    }
    if first_used(flash, area, number, 0)?.is_some() {
        return Err(Error::NotKept);
    }
    program(flash, area.bank(number), &ERASED)
}

/// The first [`GRAIN`] from here on that is not erased.
fn first_used<F: Flash>(
    flash: &mut F,
    area: Area,
    bank: u32,
    from: usize,
) -> Result<Option<usize>, F::Error> {
    let mut chunk = [0; 16 * GRAIN];
    let mut at = from;
    while at < area.bank_size() {
        let n = chunk.len().min(area.bank_size() - at);
        flash.read(area.bank(bank) + at as u32, &mut chunk[..n])?;
        if let Some(used) = chunk[..n].iter().position(|&b| b != 0xFF) {
            return Ok(Some(at + used / GRAIN * GRAIN));
        }
        at += n;
    }
    Ok(None)
}

/// Writes, and checks that flash kept it.
fn program<F: Flash>(flash: &mut F, offset: u32, data: &[u8]) -> Result<(), Error<F::Error>> {
    if data.is_empty() {
        return Ok(());
    }
    flash.program(offset, data)?;
    let mut back = [0; 4 * GRAIN];
    for (at, part) in (offset..).step_by(back.len()).zip(data.chunks(4 * GRAIN)) {
        let back = &mut back[..part.len()];
        flash.read(at, back)?;
        if back != part {
            return Err(Error::NotKept);
        }
    }
    Ok(())
}
