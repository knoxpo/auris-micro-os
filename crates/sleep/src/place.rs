//! The memory for one value that a program keeps, and which values that can be.

use core::{
    cell::UnsafeCell, fmt, hint::black_box, mem::MaybeUninit, slice, sync::atomic::AtomicU32,
};

use crate::kept::{self, HEAD, Mark};

/// A value that means the same after a new start. So no reference and no moment on the clock of this start.
///
/// It turns into bytes, because the gaps in a struct have no fixed value, and the check sum needs one.
pub trait Keep: Copy + 'static {
    /// Not more than the value takes in memory.
    #[doc(hidden)]
    const BYTES: usize;
    /// `to` has exactly [`BYTES`](Self::BYTES).
    #[doc(hidden)]
    fn put(&self, to: &mut [u8]);
    /// `None` if no value has these bytes.
    #[doc(hidden)]
    fn take(from: &[u8]) -> Option<Self>;
}

macro_rules! number {
    ($($number:ty)*) => {$(
        impl Keep for $number {
            const BYTES: usize = size_of::<Self>();
            fn put(&self, to: &mut [u8]) {
                to.copy_from_slice(&self.to_le_bytes());
            }
            fn take(from: &[u8]) -> Option<Self> {
                Some(Self::from_le_bytes(from.try_into().ok()?))
            }
        }
    )*};
}
number!(u8 u16 u32 u64 i8 i16 i32 i64 f32 f64);

impl Keep for bool {
    const BYTES: usize = 1;
    fn put(&self, to: &mut [u8]) {
        to[0] = u8::from(*self);
    }
    fn take(from: &[u8]) -> Option<Self> {
        match from {
            [0] => Some(false),
            [1] => Some(true),
            _ => None,
        }
    }
}

impl<T: Keep, const N: usize> Keep for [T; N] {
    const BYTES: usize = N * T::BYTES;
    fn put(&self, to: &mut [u8]) {
        for (item, to) in self.iter().zip(to.chunks_exact_mut(T::BYTES)) {
            item.put(to);
        }
    }
    fn take(from: &[u8]) -> Option<Self> {
        let mut parts = from.chunks_exact(T::BYTES);
        let mut items = [T::take(parts.next()?)?; N];
        for item in &mut items[1..] {
            *item = T::take(parts.next()?)?;
        }
        Some(items)
    }
}

/// One copy.
#[repr(C, align(4))]
struct Whole<T> {
    head: [AtomicU32; HEAD],
    room: MaybeUninit<T>,
}

/// Two copies of a value, in memory that stays on. See [`kept`].
pub struct Place<T>(UnsafeCell<[Whole<T>; 2]>);

// SAFETY: only `words` touches the inside, as atomics.
#[allow(unsafe_code)]
unsafe impl<T: Keep> Sync for Place<T> {}

impl<T: Keep> Place<T> {
    #[expect(
        clippy::new_without_default,
        reason = "only a static can be in that memory"
    )]
    pub const fn new() -> Self {
        assert!(0 < T::BYTES && T::BYTES <= size_of::<T>());
        assert!(size_of::<T>() <= u16::MAX as usize, "the value is too long");
        Self(UnsafeCell::new(
            [const {
                Whole {
                    head: [const { AtomicU32::new(0) }; HEAD],
                    room: MaybeUninit::zeroed(),
                }
            }; 2],
        ))
    }

    fn words(&self) -> [&[AtomicU32]; 2] {
        // What the memory holds at the start is not what `new` says, so the compiler must not know the place.
        let first = black_box(self.0.get()).cast::<Whole<T>>();
        [0, 1].map(|copy| {
            // SAFETY: each copy begins with the head, on a multiple of 4. After it, there is room for the
            // value, up to a multiple of 4. Any content is a valid number, and nobody uses this memory in
            // another way.
            #[allow(unsafe_code)]
            unsafe {
                let words = first.add(copy).cast::<AtomicU32>();
                slice::from_raw_parts(words, HEAD + T::BYTES.div_ceil(4))
            }
        })
    }

    /// The last value that this program wrote. `None` if there is none, or if it is damaged. Nothing may
    /// write meanwhile.
    pub fn read(&self, mark: &Mark) -> Option<T> {
        let mut room = MaybeUninit::<T>::zeroed();
        let bytes = bytes_of(&mut room);
        kept::read(self.words(), mark, bytes).then(|| T::take(bytes))?
    }

    /// Nothing may read or write meanwhile.
    pub fn write(&self, mark: &Mark, value: &T) {
        let mut room = MaybeUninit::<T>::zeroed();
        let bytes = bytes_of(&mut room);
        value.put(bytes);
        kept::write(self.words(), mark, bytes);
    }

    pub fn address(&self) -> usize {
        self.0.get().addr()
    }
}

impl<T> fmt::Debug for Place<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Place")
    }
}

/// Room for the bytes of a value. `room` has to be zeroed.
fn bytes_of<T: Keep>(room: &mut MaybeUninit<T>) -> &mut [u8] {
    // SAFETY: every byte has a value, and `new` has checked that it is long enough.
    #[allow(unsafe_code)]
    unsafe {
        slice::from_raw_parts_mut(room.as_mut_ptr().cast::<u8>(), T::BYTES)
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;

    use super::*;

    const MINE: Mark = *b"program1";

    fn goes_through<T: Keep + PartialEq + Debug>(values: &[T]) {
        let place = Place::<T>::new();
        assert_eq!(place.read(&MINE), None);
        for value in values {
            place.write(&MINE, value);
            assert_eq!(place.read(&MINE), Some(*value));
            assert_eq!(place.read(b"program2"), None);
        }
        let end = place.words()[1].as_ptr_range().end.addr();
        assert!(end <= place.address() + size_of::<Place<T>>());
    }

    #[test]
    fn values_come_back() {
        goes_through(&[0u8, 7, 255]);
        goes_through(&[i64::MIN, -1, 5]);
        goes_through(&[1.5f32, -0.25]);
        goes_through(&[f64::MAX, 0.0]);
        goes_through(&[true, false, true]);
        goes_through(&[[1u16, 2, 3], [4, 5, 6]]);
        goes_through(&[[[true, false], [false, true]]]);
        goes_through(&[core::array::from_fn::<u16, 96, _>(|i| i as u16 * 600)]);
        goes_through(&[[9u8; 5]]);
    }

    #[test]
    fn bytes_that_are_no_value_give_nothing() {
        assert_eq!(bool::take(&[2]), None);
        assert_eq!(<[bool; 2]>::take(&[0, 3]), None);
        let place = Place::<bool>::new();
        kept::write(place.words(), &MINE, &[2]);
        assert_eq!(place.read(&MINE), None);
    }
}
