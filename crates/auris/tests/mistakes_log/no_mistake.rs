#![forbid(unsafe_code)]

use auris::log::{self, debug, error, info, warn};

fn main() {
    let (tank, degrees) = (2u8, -61i32);
    const NAME: &str = "left";
    error!("without a value");
    warn!("tank {} is at {} C", tank, degrees);
    info!("{tank} {degrees:x} {:#x} {:.2} {{}} {NAME}", 7usize, 1.5f32,);
    debug!("{} {}", { tank + 1 }, tank > 1);
    let name = NAME;
    info!("{}", name);
    // Whatever stands there, it is a number of its own.
    log::info!("{}", if tank > 1 { 1u64 } else { 2 });
}
