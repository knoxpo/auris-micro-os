//! Wake locks: who keeps the device awake, and for how long.
//!
//! Times are in milliseconds of any clock that may wrap.

/// So many locks of the program have a name at a time.
pub const OF_PROGRAM: usize = 8;
/// And so many of the system.
pub const OF_SYSTEM: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Program,
    System,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lock {
    pub name: &'static str,
    pub since: u32,
    /// The time that it should not exceed.
    pub limit: u32,
}

impl Lock {
    pub fn held(&self, now: u32) -> u32 {
        now.wrapping_sub(self.since)
    }
}

/// What [`Locks::hold`] gives, and [`Locks::release`] takes back.
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub struct Held(u8);

/// There was no place for the name.
const NAMELESS: u8 = u8::MAX;

#[derive(Debug)]
pub struct Locks {
    /// Those of the program first.
    places: [Option<Lock>; OF_PROGRAM + OF_SYSTEM],
    nameless: u32,
    /// One bit for each place whose lock was reported as too long.
    warned: u16,
}

impl Locks {
    #[expect(clippy::new_without_default, reason = "belongs in a static")]
    pub const fn new() -> Self {
        Self {
            places: [None; OF_PROGRAM + OF_SYSTEM],
            nameless: 0,
            warned: 0,
        }
    }

    /// It always holds. Only its name can be missing, if every place is taken.
    pub fn hold(&mut self, owner: Owner, name: &'static str, now: u32, limit: u32) -> Held {
        let places = match owner {
            Owner::Program => 0..OF_PROGRAM,
            Owner::System => OF_PROGRAM..OF_PROGRAM + OF_SYSTEM,
        };
        for place in places {
            if self.places[place].is_none() {
                self.warned &= !(1 << place);
                self.places[place] = Some(Lock {
                    name,
                    since: now,
                    limit,
                });
                return Held(place as u8);
            }
        }
        self.nameless += 1;
        Held(NAMELESS)
    }

    pub fn release(&mut self, held: Held) {
        if held.0 == NAMELESS {
            self.nameless -= 1;
        } else {
            self.places[usize::from(held.0)] = None;
        }
    }

    pub fn is_free(&self) -> bool {
        self.nameless == 0 && self.places.iter().all(Option::is_none)
    }

    /// Those with a name.
    pub fn iter(&self) -> impl Iterator<Item = Lock> + '_ {
        self.places.iter().flatten().copied()
    }

    /// How many hold without a name.
    pub fn nameless(&self) -> u32 {
        self.nameless
    }

    /// A lock that is held for longer than its time. Each comes once.
    pub fn too_long(&mut self, now: u32) -> Option<Lock> {
        for (place, lock) in self.places.iter().enumerate() {
            if let Some(lock) = lock
                && lock.held(now) > lock.limit
                && self.warned & 1 << place == 0
            {
                self.warned |= 1 << place;
                return Some(*lock);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use std::vec::Vec;

    use super::*;

    const NAMES: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];

    #[test]
    fn it_holds_until_the_last_one_ends() {
        let mut locks = Locks::new();
        assert!(locks.is_free());
        let a = locks.hold(Owner::Program, "a", 0, 10);
        let b = locks.hold(Owner::System, "b", 5, 10);
        locks.release(a);
        assert!(!locks.is_free());
        assert_eq!(locks.iter().map(|l| l.name).collect::<Vec<_>>(), ["b"]);
        locks.release(b);
        assert!(locks.is_free());
    }

    #[test]
    fn one_without_a_place_still_holds() {
        let mut locks = Locks::new();
        let mut held: Vec<_> = NAMES
            .map(|name| locks.hold(Owner::Program, name, 0, 1))
            .into();
        assert_eq!((locks.iter().count(), locks.nameless()), (OF_PROGRAM, 2));
        // The program cannot take the places of the system.
        let system = locks.hold(Owner::System, "i2c", 0, 1);
        assert!(locks.iter().any(|l| l.name == "i2c"));
        locks.release(system);
        for held in held.drain(..OF_PROGRAM) {
            locks.release(held);
        }
        assert_eq!(locks.iter().count(), 0);
        assert!(!locks.is_free());
        for held in held {
            locks.release(held);
        }
        assert!(locks.is_free());
    }

    #[test]
    fn it_warns_once_and_goes_on_holding() {
        let mut locks = Locks::new();
        // The clock wraps meanwhile.
        let start = u32::MAX - 50;
        let long = locks.hold(Owner::Program, "long", start, 100);
        let _other = locks.hold(Owner::Program, "other", start, 1000);
        assert_eq!(locks.too_long(start.wrapping_add(100)), None);
        let late = start.wrapping_add(101);
        assert_eq!(locks.too_long(late).map(|l| l.name), Some("long"));
        assert_eq!(locks.too_long(late), None);
        assert!(!locks.is_free());
        // A new one in the same place is a new one.
        locks.release(long);
        let _again = locks.hold(Owner::Program, "again", late, 1);
        assert_eq!(
            locks.too_long(late.wrapping_add(2)).map(|l| l.name),
            Some("again")
        );
    }
}
