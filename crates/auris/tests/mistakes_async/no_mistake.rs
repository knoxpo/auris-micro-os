#![no_main]
#![forbid(unsafe_code)]

use auris::{Spawner, embassy_time::Timer};

#[auris::main(priority = 5, stack = 4096)]
async fn main(spawner: Spawner) {
    spawner.spawn(blink("one").unwrap());
    spawner.spawn(blink("two").unwrap());
}

#[auris::task(pool_size = 2)]
async fn blink(_name: &'static str) -> ! {
    loop {
        Timer::after_millis(500).await;
    }
}
