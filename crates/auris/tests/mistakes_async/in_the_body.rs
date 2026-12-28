#![no_main]

#[auris::main(priority = 5, stack = 4096)]
async fn main(_spawner: auris::Spawner) {
    let _: u32 = "text";
    //~ error at `"text"`: mismatched types
}
