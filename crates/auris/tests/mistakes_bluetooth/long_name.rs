#![crate_type = "lib"]

use auris::bluetooth;

#[bluetooth::device(name = "A name that has more than 29 bytes")]
//~ error at `"A name that has more than 29 bytes"`: evaluation panicked: the name of a Bluetooth device has 1 to 29 bytes
pub struct Lamp {
    light: Light,
}

#[bluetooth::service(uuid = "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20")]
pub struct Light {
    #[value(uuid = 1, read)]
    on: bool,
}
