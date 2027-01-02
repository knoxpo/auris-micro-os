#![crate_type = "lib"]

use auris::bluetooth;

#[bluetooth::device(name = "Lamp")]
pub struct Lamp {}
//~ error at `Lamp`: this belongs on a struct with services as its fields
