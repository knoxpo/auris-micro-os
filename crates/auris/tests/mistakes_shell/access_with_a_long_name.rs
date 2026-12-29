#![no_main]
use auris::shell::Access;

pub const ACCESS: Access = Access::new("greenhouse-light-and-heater-contr", &[]);
//~ error at `Access::new("greenhouse-light-and-heater-contr", &[])`: evaluation panicked: the product of a shell has 1 to 32 visible ASCII characters. Write a shorter name here
