#![crate_type = "lib"]

use auris::bluetooth;

#[bluetooth::service(uuid = "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20")]
pub struct Light {
    #[value(read)]
    //~ error at `value`: `uuid` is missing, such as `uuid = "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20"`
    on: bool,
}
