#![crate_type = "lib"]

use auris::bluetooth;

#[bluetooth::device(name = "Lamp")]
pub struct Lamp {
    //~ error at `Lamp`: evaluation panicked: a Bluetooth device has at most 10 values with `notify`
    light: Light,
    other: Other,
}

#[bluetooth::service(uuid = 0x180F)]
pub struct Light {
    #[value(uuid = 1, notify)]
    a: u8,
    #[value(uuid = 2, notify)]
    b: u8,
    #[value(uuid = 3, notify)]
    c: u8,
    #[value(uuid = 4, notify)]
    d: u8,
    #[value(uuid = 5, notify)]
    e: u8,
    #[value(uuid = 6, notify)]
    f: u8,
}

#[bluetooth::service(uuid = 0x1810)]
pub struct Other {
    #[value(uuid = 1, notify)]
    a: u8,
    #[value(uuid = 2, notify)]
    b: u8,
    #[value(uuid = 3, notify)]
    c: u8,
    #[value(uuid = 4, notify)]
    d: u8,
    #[value(uuid = 5, notify)]
    e: u8,
}
