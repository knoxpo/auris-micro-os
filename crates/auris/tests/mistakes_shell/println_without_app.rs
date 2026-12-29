#![no_main]
use auris::shell;

pub fn say(brightness: u8) {
    shell::println!("it is dark");
    //~ error at `shell::println!("it is dark")`: the app and a comma come first, such as `shell::println!(SHELL, "it is dark")`
    shell::println!("brightness {} %", brightness);
    //~ error at `shell::println!("brightness {} %", brightness)`: the app and a comma come first, such as `shell::println!(SHELL, "it is dark")`
}
