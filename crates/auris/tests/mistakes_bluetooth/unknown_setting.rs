#![crate_type = "lib"]

use auris::bluetooth;

#[bluetooth::device(name = "Lamp", pin = 1234)]
//~ error at `pin`: there is no setting `pin`. There are `name`, `connections` and `remember`
pub struct Lamp {
    light: Light,
}

#[bluetooth::service(uuid = "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20")]
pub struct Light {
    #[value(uuid = 1, read)]
    on: bool,
}
