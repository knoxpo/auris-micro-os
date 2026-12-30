//! What a program can keep through deep sleep, compiled for this computer. There is no such memory here, so
//! nothing reads or writes a static.
#![deny(unsafe_code, warnings)]

use auris::sleep::{Keep, Kept};

#[auris::kept]
static COUNT: Kept<u32> = Kept::new();

mod inner {
    /// More than one attribute, and a name with a module.
    #[auris::kept]
    #[allow(dead_code)]
    pub static READINGS: auris::sleep::Kept<[u16; 96]> = auris::sleep::Kept::new();
}

#[derive(Clone, Copy, Debug, PartialEq, Kept)]
struct Best {
    // The macro has names such as `to`, `from` and `part0` too.
    from: u8,
    to: [i32; 2],
    part0: bool,
    r#loop: Pair,
}

#[derive(Clone, Copy, Debug, PartialEq, Kept)]
struct Pair(u64, u8);

#[derive(Clone, Copy, Debug, PartialEq, Kept)]
struct Any<T, const N: usize>
where
    T: Default,
{
    items: [T; N],
}

fn there_and_back<T: Keep + PartialEq + core::fmt::Debug>(value: T, bytes: &[u8]) {
    let mut room = vec![0; T::BYTES];
    value.put(&mut room);
    assert_eq!(room, bytes);
    assert_eq!(T::take(&room), Some(value));
    assert!(T::BYTES <= size_of::<T>());
    // Neither too few nor a byte that is no value.
    assert_eq!(T::take(&room[1..]), None);
}

#[test]
fn a_struct_has_the_bytes_of_its_fields_without_gaps() {
    let best = Best {
        from: 1,
        to: [2, -1],
        part0: true,
        r#loop: Pair(3, 4),
    };
    let bytes = [
        1, 2, 0, 0, 0, 255, 255, 255, 255, 1, 3, 0, 0, 0, 0, 0, 0, 0, 4,
    ];
    there_and_back(best, &bytes);
    let mut wrong = bytes;
    wrong[9] = 2;
    assert_eq!(Best::take(&wrong), None);
    there_and_back(Any::<u16, 2> { items: [5, 6] }, &[5, 0, 6, 0]);
}

#[test]
fn a_static_can_have_any_of_them() {
    static BEST: Kept<Best> = Kept::new();
    assert!(format!("{COUNT:?} {BEST:?}").starts_with("Kept("));
}
