//! What the device is now, and what each phone still has to hear about it.

use core::marker::PhantomData;

use crate::auris::{Reason, Sync, Synced};
use crate::connection::{Answer, Connection, NotSent, Ticket, Why};
use crate::limits::{BUSY_MS, PHONES};
use crate::message::Record;
use crate::wire::{Raw, Writer};

/// The state records of a product. The generated code implements it.
pub trait Records {
    /// The ID of each, and the largest size of its fields.
    const ALL: &'static [(u8, usize)];
}

/// All state records of a product, for up to two phones. The generated code names the type, with its
/// sizes: `messages::State`.
///
/// **Set every record before the first phone can connect.** One without a value is never sent.
///
/// The records share one counter, the revision. A phone gets the changes that it does not have, the
/// oldest first. A record that changes again before it is sent keeps its place, and only its newest
/// value goes out. So a slow phone takes no more memory, and no record waits for ever behind one that
/// changes all the time.
pub struct State<R, const RECORDS: usize, const BYTES: usize> {
    start: u32,
    revision: u32,
    /// The last change of each record. 0 if it has no value yet.
    changed: [u32; RECORDS],
    lengths: [u16; RECORDS],
    /// The fields of all records, each with room for its largest size.
    fields: [u8; BYTES],
    phones: [Option<Progress<RECORDS>>; PHONES],
    records: PhantomData<fn() -> R>,
}

struct Progress<const RECORDS: usize> {
    connection: u32,
    /// The oldest change of each record that this phone does not have. 0 if it has them all.
    waiting: [u32; RECORDS],
    /// The Sync that waits for its reply, and the last revision that it is about.
    syncing: Option<(Ticket, u32)>,
}

/// The place of a record in the list, and where its bytes begin.
const fn place<R: Records, T: Record>() -> (usize, usize) {
    let (mut at, mut start) = (0, 0);
    while at < R::ALL.len() {
        let (id, most) = R::ALL[at];
        if id == T::ID && most == T::MOST {
            return (at, start);
        }
        start += most;
        at += 1;
    }
    panic!("this record is not from the schema of this state")
}

impl<R: Records, const RECORDS: usize, const BYTES: usize> State<R, RECORDS, BYTES> {
    const FITS: () = {
        let (mut at, mut bytes) = (0, 0);
        while at < R::ALL.len() {
            bytes += R::ALL[at].1;
            at += 1;
        }
        assert!(at == RECORDS && bytes == BYTES, "the sizes are wrong");
    };

    /// `start` is a random number, a new one for each start of the device. It tells a phone that the
    /// revisions began again.
    pub const fn new(start: u32) -> Self {
        let () = Self::FITS;
        Self {
            start,
            revision: 0,
            changed: [0; RECORDS],
            lengths: [0; RECORDS],
            fields: [0; BYTES],
            phones: [const { None }; PHONES],
            records: PhantomData,
        }
    }

    /// A counter that is nearly full, which would take months to reach.
    #[cfg(test)]
    pub(crate) fn with_revision(start: u32, revision: u32) -> Self {
        Self {
            revision,
            ..Self::new(start)
        }
    }

    /// Start number and revision.
    #[cfg(test)]
    pub(crate) fn at(&self) -> (u32, u32) {
        (self.start, self.revision)
    }

    /// Gives a record its value. The same value as before is no change, and is not sent. Fails if a
    /// field breaks a limit of the schema, and then the old value stays.
    pub fn set<T: Record>(&mut self, record: &T) -> Result<(), Why> {
        let (at, start) = const { place::<R, T>() };
        let mut new = [0; BYTES];
        let mut to = Writer::new(&mut new[..T::MOST]);
        to.put(record);
        let new = to.result()?;
        let old = usize::from(self.lengths[at]);
        if self.changed[at] != 0 && self.fields[start..][..old] == *new {
            return Ok(());
        }
        self.fields[start..][..new.len()].copy_from_slice(new);
        self.lengths[at] = new.len() as u16;
        if self.revision == u32::MAX {
            self.begin_again();
        }
        self.revision += 1;
        self.changed[at] = self.revision;
        for phone in self.phones.iter_mut().flatten() {
            if phone.waiting[at] == 0 {
                phone.waiting[at] = self.revision;
            }
        }
        Ok(())
    }

    /// The counter is full. This is as if the device had started again: another start number, and
    /// every phone gets every record.
    #[cold]
    fn begin_again(&mut self) {
        self.start = self.start.wrapping_add(1);
        self.revision = 0;
        for changed in self.changed.iter_mut().filter(|c| **c != 0) {
            self.revision += 1;
            *changed = self.revision;
        }
        for phone in self.phones.iter_mut().flatten() {
            phone.waiting = self.changed;
            if let Some((_, until)) = &mut phone.syncing {
                *until = self.revision;
            }
        }
    }

    /// Takes a `Sync` of a phone. [`next`](Self::next) then gives what it does not have, and the reply.
    /// If this gives an answer, send it: it refuses this request, or an earlier Sync that was still
    /// running, because only the newest one counts.
    pub fn sync(&mut self, phone: &mut Connection, ticket: Ticket, known: &Sync) -> Option<Answer> {
        if !phone.sees_product() {
            return phone.refuse(ticket, Reason::Version, 0);
        }
        let connection = phone.id();
        let own = |p: &Option<Progress<RECORDS>>| p.as_ref().map(|p| p.connection);
        let mut places = self.phones.iter();
        let at = places
            .position(|p| own(p) == Some(connection))
            .or_else(|| self.phones.iter().position(Option::is_none));
        let Some(at) = at else {
            return phone.refuse(ticket, Reason::Busy, BUSY_MS);
        };
        // A phone cannot know a later revision than ours. If it says so, it knows nothing of use.
        let all = known.start != self.start || known.revision > self.revision;
        let known = if all { 0 } else { known.revision };
        let before = self.phones[at].replace(Progress {
            connection,
            waiting: self.changed.map(|c| if c > known { c } else { 0 }),
            syncing: Some((ticket, self.revision)),
        });
        let (earlier, _) = before?.syncing?;
        phone.refuse(earlier, Reason::NotNow, 0)
    }

    /// Writes the next message that this phone has to get, or `None` if it has everything, or has not
    /// asked with `Sync` yet. **Ask only when there is room to send it, and never drop it:** if it cannot
    /// be sent, end the connection. The same if this fails, because it would fail again.
    pub fn next<'b>(
        &mut self,
        phone: &mut Connection,
        out: &'b mut [u8],
    ) -> Result<Option<&'b [u8]>, Why> {
        let mut phones = self.phones.iter_mut().flatten();
        let Some(progress) = phones.find(|p| p.connection == phone.id()) else {
            return Ok(None);
        };
        let waiting = progress.waiting.iter().copied().enumerate();
        let oldest = waiting.filter(|w| w.1 != 0).min_by_key(|w| w.1);
        let done = |until| oldest.is_none_or(|(_, waiting)| waiting > until);
        if let Some((ticket, until)) = progress.syncing.take_if(|s| done(s.1)) {
            let start = self.start;
            let revision = oldest.map_or(self.revision, |_| until);
            let sent = phone.reply(ticket, &Synced { start, revision }, out);
            return sent.map(Some).map_err(|NotSent { why, ticket }| {
                progress.syncing = Some((ticket, until));
                why
            });
        }
        let Some((at, waiting)) = oldest else {
            return Ok(None);
        };
        // The phone takes this number for everything that it knows. So as long as another record waits
        // for a change before the last one of this record, only the first change of this one counts.
        let last = self.changed[at];
        let mut others = progress.waiting.iter().enumerate();
        let behind = others.any(|(other, w)| other != at && (1..last).contains(w));
        let revision = if behind { waiting } else { last };
        let start: usize = R::ALL[..at].iter().map(|r| r.1).sum();
        let fields = Raw(&self.fields[start..][..self.lengths[at].into()]);
        let sent = phone.tell_fields(0x41, 128 + R::ALL[at].0, &(revision, fields), out)?;
        progress.waiting[at] = 0;
        Ok(Some(sent))
    }

    /// The connection is gone. Without this, its place stays taken.
    pub fn end(&mut self, phone: &Connection) {
        self.end_connection(phone.id());
    }

    /// The same, if only the number of the connection is left.
    pub fn end_connection(&mut self, connection: u32) {
        for place in &mut self.phones {
            if place.as_ref().is_some_and(|p| p.connection == connection) {
                *place = None;
            }
        }
    }
}
