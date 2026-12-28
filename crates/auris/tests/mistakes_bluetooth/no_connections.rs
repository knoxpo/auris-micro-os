#![crate_type = "lib"]

use auris::bluetooth;

#[bluetooth::device(name = "Lamp", connections = 0)]
//~ error at `0`: evaluation panicked: a device needs at least one connection
pub struct Lamp {
    light: Light,
}

#[bluetooth::service(uuid = "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20")]
pub struct Light {
    #[value(uuid = 1, read)]
    on: bool,
}
