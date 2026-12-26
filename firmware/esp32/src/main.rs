#![no_std]
#![no_main]

use esp_backtrace as _;
use esp_hal::{delay::Delay, main};
use esp_println::println;

esp_bootloader_esp_idf::esp_app_desc!();

#[main]
fn main() -> ! {
    let _peripherals = esp_hal::init(esp_hal::Config::default());
    println!("{} {}", auris_kernel::NAME, auris_kernel::VERSION);

    let delay = Delay::new();
    loop {
        delay.delay_millis(1000);
    }
}
