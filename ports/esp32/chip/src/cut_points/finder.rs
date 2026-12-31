//! Tells at which numbered point of an update a flash operation is. Knows no chip, so the tests of
//! `auris-ota` compare it with their own numbers.

use auris_boot::{Layout, Region, Slot};

/// Where the state words are in the record of the slot choice.
const TRIED_AT: u32 = 20;
const CONFIRMED_AT: u32 = 24;

/// What is about to happen to flash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Read(u32),
    /// The offset and the length.
    Program(u32, usize),
    Erase(u32),
}

/// Follows an update from operation to operation. The points are those of the plan:
///
/// 1. An erase in the slot that does not run
/// 2. A write of the image there
/// 3. All of the image is there, and its check begins
/// 4. The write of the image record, after the check
/// 5. The erase for the slot choice
/// 6. The write of the slot choice
/// 7. The restart
/// 8. The trial, before the confirmation
/// 9. The write of the confirmation
/// 10. A change of the settings after it
/// 11. The bootloader marks the new version as tried
///
/// No flash operation belongs to 7 and 8, so this never finds them.
#[derive(Debug, Default)]
pub struct Finder {
    /// Where the last pages were written, from and to. They are read back at once.
    written: (u32, u32),
    /// The saved progress is being read. What is in the slot is then compared with it, which looks like
    /// the check and is not.
    resuming: bool,
    recorded: bool,
    selected: bool,
    confirmed: bool,
}

impl Finder {
    pub const fn new() -> Self {
        Self {
            written: (0, 0),
            resuming: false,
            recorded: false,
            selected: false,
            confirmed: false,
        }
    }

    /// Whether a new version starts at the next reset.
    pub fn is_selected(&self) -> bool {
        self.selected
    }

    /// The point of the next operation, if it has one. `running` is `None` in the bootloader.
    pub fn next(
        &mut self,
        layout: &Layout,
        progress: Option<Region>,
        settings: Region,
        running: Option<Slot>,
        operation: Operation,
    ) -> Option<u8> {
        let slot_b = layout.slot_b?;
        let choice = |at: u32| {
            slot_b
                .selection
                .iter()
                .any(|s| (*s..*s + layout.sector_size).contains(&at))
        };
        let state = |at: u32| at % layout.sector_size;
        let Some(running) = running else {
            return match operation {
                Operation::Program(at, 4) if choice(at) && state(at) == TRIED_AT => Some(11),
                _ => None,
            };
        };
        let slot = layout.slot_region(running.other());
        let holds = |part: Region, at: u32| (part.start..part.end).contains(&at);
        let (start, end) = self.written;
        self.written = match operation {
            Operation::Program(at, length) if at == end => (start, at + length as u32),
            Operation::Program(at, length) => (at, at + length as u32),
            Operation::Read(at) if (start..end).contains(&at) => return None,
            _ => (0, 0),
        };
        match operation {
            Operation::Read(at) if progress.is_some_and(|part| at == part.start) => {
                self.resuming = true;
                None
            }
            Operation::Read(at) if at == slot.start && !self.recorded => {
                (!core::mem::take(&mut self.resuming)).then_some(3)
            }
            // Nothing was saved, or it was of another release.
            Operation::Erase(at) | Operation::Program(at, _) if holds(slot, at) => {
                self.resuming = false;
                self.in_slot(operation, at == layout.image_record(running.other()))
            }
            Operation::Erase(at) if choice(at) && self.recorded => Some(5),
            Operation::Program(at, _) if choice(at) && self.recorded => {
                self.selected = true;
                Some(6)
            }
            Operation::Program(at, 4) if choice(at) && state(at) == CONFIRMED_AT => {
                self.confirmed = true;
                Some(9)
            }
            Operation::Erase(at) | Operation::Program(at, _)
                if self.confirmed && holds(settings, at) =>
            {
                Some(10)
            }
            _ => None,
        }
    }
    fn in_slot(&mut self, operation: Operation, record: bool) -> Option<u8> {
        Some(match operation {
            Operation::Program(..) if record => {
                self.recorded = true;
                4
            }
            Operation::Program(..) => 2,
            _ => 1,
        })
    }
}
