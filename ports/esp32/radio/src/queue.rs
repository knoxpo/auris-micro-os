//! The items of a queue whose sizes are known only while the program runs, as the closed library
//! makes them. The kernel's own queue gets its size when it is compiled. This part only moves
//! bytes. `services` lets threads wait.

/// The first and the number of items in a ring. The memory for them is somewhere else.
#[derive(Debug)]
pub(crate) struct Ring {
    pub length: usize,
    pub item_size: usize,
    first: usize,
    count: usize,
}

impl Ring {
    pub const fn new(length: usize, item_size: usize) -> Self {
        Self {
            length,
            item_size,
            first: 0,
            count: 0,
        }
    }

    /// Where in the memory the next item goes, in bytes. `None` if the ring is full.
    pub fn push(&mut self) -> Option<usize> {
        let free = self.count < self.length;
        free.then(|| {
            let place = (self.first + self.count) % self.length;
            self.count += 1;
            place * self.item_size
        })
    }

    /// Where the oldest item is, in bytes. The caller must copy it before the next `push`.
    pub fn pop(&mut self) -> Option<usize> {
        (self.count > 0).then(|| {
            let place = self.first;
            self.first = (self.first + 1) % self.length;
            self.count -= 1;
            place * self.item_size
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_order_and_the_limit() {
        let mut ring = Ring::new(3, 8);
        assert_eq!(ring.pop(), None);
        // Several times around, so that the ring wraps at every place.
        for start in 0..7 {
            let places = [0, 1, 2].map(|n| (start + n) % 3 * 8);
            for place in places {
                assert_eq!(ring.push(), Some(place));
            }
            assert_eq!(ring.push(), None);
            for place in places {
                assert_eq!(ring.pop(), Some(place));
            }
            assert_eq!(ring.pop(), None);
            // Moves the start on by one.
            ring.push();
            ring.pop();
        }
    }

    #[test]
    fn a_ring_without_places_is_always_full() {
        let mut ring = Ring::new(0, 8);
        assert_eq!((ring.push(), ring.pop()), (None, None));
    }
}
