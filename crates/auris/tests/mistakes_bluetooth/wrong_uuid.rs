#![crate_type = "lib"]

use auris::bluetooth;

#[bluetooth::service(uuid = "6b2f0000")]
//~ error at `"6b2f0000"`: this is no UUID. It looks like "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20", or like 0x180F
pub struct Light {
    #[value(uuid = 1, read)]
    on: bool,
}
