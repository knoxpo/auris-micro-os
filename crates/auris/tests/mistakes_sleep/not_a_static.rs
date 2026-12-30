#![no_std]
#![crate_type = "lib"]

#[auris::kept]
pub fn count() {}
//~ error at `pub fn count() {}`: `#[auris::kept]` belongs in front of a static, such as `static COUNT: Kept<u32> = Kept::new();`
