#![crate_type = "lib"]

use auris::bluetooth;

#[bluetooth::service(uuid = 1)]
//~ error at `#[bluetooth::service(uuid = 1)]`: this belongs on a struct with values as its fields
pub enum Light {}
