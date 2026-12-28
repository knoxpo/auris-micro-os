//! What an app keeps of the state of a device. The Dart code of `SyncedState` follows the same rules.

use std::collections::{BTreeMap, BTreeSet};

use auris_protocol::auris::{Sync, Synced};

#[derive(Default)]
pub struct App {
    start: u32,
    revision: u32,
    /// The device has said that this is all.
    pub current: bool,
    /// The revision of the last record since the sync began.
    last: u32,
    /// The records that came since then.
    seen: BTreeSet<u8>,
    /// The fields of each record, by its ID.
    pub records: BTreeMap<u8, Vec<u8>>,
}

impl App {
    pub fn known(&self) -> (u32, u32) {
        (self.start, self.revision)
    }

    pub fn sync(&mut self) -> Sync {
        self.current = false;
        self.seen.clear();
        self.last = 0;
        Sync {
            start: self.start,
            revision: self.revision,
        }
    }

    /// Takes a state message, without its header.
    pub fn record(&mut self, id: u8, message: &[u8]) {
        let (revision, fields) = message.split_first_chunk().unwrap();
        self.records.insert(id, fields.to_vec());
        self.seen.insert(id);
        self.last = u32::from_le_bytes(*revision);
        if self.current {
            self.revision = self.last;
        }
    }

    pub fn synced(&mut self, synced: &Synced) {
        if synced.start != self.start {
            self.records.retain(|id, _| self.seen.contains(id));
        }
        self.start = synced.start;
        self.revision = synced.revision.max(self.last);
        self.current = true;
    }

    pub fn lost(&mut self) {
        self.current = false;
    }
}
