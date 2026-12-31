#![no_main]
use auris::shell::Access;

pub const ACCESS: Access = Access::new("lamp", &[(2, &[1; 65]), (3, &[2; 65]), (2, &[3; 65])]);
//~ error at `Access::new("lamp", &[(2, &[1; 65]), (3, &[2; 65]), (2, &[3; 65])])`: evaluation panicked: two keys of a shell have the same ID. `auris ota key <name> --id <N>` makes one with another
