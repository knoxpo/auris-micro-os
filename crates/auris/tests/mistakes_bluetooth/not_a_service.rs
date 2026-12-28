#![crate_type = "lib"]

use auris::bluetooth;

#[bluetooth::device(name = "Lamp")]
pub struct Lamp {
    light: u8,
    //~ error at `u8`: `u8` is no Bluetooth service
    //~ error at `u8`: `u8` is no Bluetooth service
    //~ error at `u8`: `u8` is no Bluetooth service
}
