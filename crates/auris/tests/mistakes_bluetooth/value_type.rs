#![crate_type = "lib"]

use auris::bluetooth;

#[bluetooth::service(uuid = "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20")]
pub struct Light {
    #[value(uuid = 1, read)]
    on: char,
    //~ error at `char`: the trait bound `char: AsGatt` is not satisfied
    //~ error at `char`: the trait bound `char: AsGatt` is not satisfied
}
