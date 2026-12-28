//! Tests that need a phone with a role. They are inside the package, because
//! `Verified::without_proof_in_a_test` is not in any program.

mod connection;
mod damaged;
mod proposal;

#[rustfmt::skip]
#[path = "../../tests/everything/messages.rs"]
#[allow(dead_code)]
mod everything;
#[rustfmt::skip]
#[path = "../../tests/lamp/messages.rs"]
#[allow(dead_code)]
mod lamp;

/// The same numbers each time.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 32) as u32
    }

    fn below(&mut self, end: usize) -> usize {
        self.next() as usize % end
    }
}
