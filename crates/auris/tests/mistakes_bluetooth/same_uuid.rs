#![crate_type = "lib"]

use auris::bluetooth;

#[bluetooth::service(uuid = "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20")]
pub struct Light {
    #[value(uuid = 1, read)]
    on: bool,
    #[value(uuid = 0x0001, read)]
    bright: u8,
    //~ error at `bright`: another value of this service has the same `uuid`
}
