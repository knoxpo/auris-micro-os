#![crate_type = "lib"]

use auris::bluetooth;

#[bluetooth::service(uuid = "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20")]
pub struct Light {
    #[value(uuid = 1, read, initial = [0; 513])]
    on: [u8; 513],
    //~ error at `[u8; 513]`: evaluation panicked: a value in Bluetooth has at most 512 bytes
}
