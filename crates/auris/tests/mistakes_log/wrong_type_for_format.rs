fn main() {
    let volts = 1.5f32;
    auris::log::info!("{:x}", volts);
    //~ error at `volts`: `f32` cannot be shown with `{:x}`
    //~ also: for whole numbers up to 64 bits
    auris::log::info!("{:#x}", true);
    //~ error at `true`: `bool` cannot be shown with `{:x}`
    auris::log::info!("{} {:.2}", 1u8, 7u8);
    //~ error at `7u8`: `u8` cannot be shown with a number of digits
    //~ also: is for an `f32`
    auris::log::info!("{:.3}", "text");
    //~ error at `"text"`: `&str` cannot be shown with a number of digits
}
