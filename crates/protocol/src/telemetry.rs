//! Readings on their way to the phones.

use crate::connection::{Connection, Why};
use crate::limits::{PHONES, READINGS};
use crate::message::{HEADER, Message, Reading, Telemetry};
use crate::wire::{Raw, Writer};

/// The last readings, for up to two phones that each read them at their own speed. When it is full, the
/// oldest one goes. The generated code names the type, with the size of its largest reading:
/// `messages::Readings`.
pub struct Readings<const BYTES: usize, const LENGTH: usize = READINGS> {
    count: u16,
    kept: [Kept<BYTES>; LENGTH],
    /// Where the next one goes.
    next: usize,
    phones: [Option<Place>; PHONES],
}

#[derive(Clone, Copy)]
struct Kept<const BYTES: usize> {
    kind: u8,
    length: u8,
    /// Count, time and values.
    fields: [u8; BYTES],
}

struct Place {
    connection: u32,
    /// How many of the newest readings this phone does not have.
    waiting: usize,
}

impl<const BYTES: usize, const LENGTH: usize> Default for Readings<BYTES, LENGTH> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const BYTES: usize, const LENGTH: usize> Readings<BYTES, LENGTH> {
    pub const fn new() -> Self {
        const { assert!(LENGTH > 0 && BYTES <= u8::MAX as usize) };
        let empty = Kept {
            kind: 0,
            length: 0,
            fields: [0; BYTES],
        };
        Self {
            count: 0,
            kept: [empty; LENGTH],
            next: 0,
            phones: [const { None }; PHONES],
        }
    }

    /// Adds a reading. `at_ms` is the time since the start, and wraps, like the count. Fails if a value
    /// breaks a limit of the schema, and then nothing is counted.
    pub fn publish<T: Telemetry>(&mut self, at_ms: u32, values: &T) -> Result<(), Why> {
        const { assert!(<Reading<T> as Message>::MOST - HEADER <= BYTES) };
        let mut fields = [0; BYTES];
        let mut to = Writer::new(&mut fields);
        to.put(&self.count);
        to.put(&at_ms);
        to.put(values);
        let length = to.result()?.len() as u8;
        self.kept[self.next] = Kept {
            kind: 128 + T::ID,
            length,
            fields,
        };
        self.next = (self.next + 1) % LENGTH;
        self.count = self.count.wrapping_add(1);
        for phone in self.phones.iter_mut().flatten() {
            phone.waiting = LENGTH.min(phone.waiting + 1);
        }
        Ok(())
    }

    /// Writes the next reading for this phone. `None` if there is none, or if the phone may not see any.
    /// Ask only for a phone that wants telemetry. Its first call gives nothing, and it gets what is
    /// published after that. If this fails, that reading is lost, and the next call gives the one after it.
    pub fn next<'b>(
        &mut self,
        phone: &Connection,
        out: &'b mut [u8],
    ) -> Result<Option<&'b [u8]>, Why> {
        if !phone.sees_product() {
            return Ok(None);
        }
        let connection = phone.id();
        let mut known = self.phones.iter_mut().flatten();
        let Some(place) = known.find(|p| p.connection == connection) else {
            if let Some(free) = self.phones.iter_mut().find(|p| p.is_none()) {
                let waiting = 0;
                *free = Some(Place {
                    connection,
                    waiting,
                });
            }
            return Ok(None);
        };
        if place.waiting == 0 {
            return Ok(None);
        }
        let reading = &self.kept[(self.next + LENGTH - place.waiting) % LENGTH];
        place.waiting -= 1;
        let fields = Raw(&reading.fields[..reading.length.into()]);
        phone
            .tell_fields(0x42, reading.kind, &fields, out)
            .map(Some)
    }

    /// The connection is gone. Without this, its place stays taken.
    pub fn end(&mut self, phone: &Connection) {
        for place in &mut self.phones {
            if place.as_ref().is_some_and(|p| p.connection == phone.id()) {
                *place = None;
            }
        }
    }
}
