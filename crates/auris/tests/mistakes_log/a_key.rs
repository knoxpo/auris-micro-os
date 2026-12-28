fn main() {
    let key = [0u8; 32];
    auris::log::info!("the key is {}", key);
    //~ error at `key`: `[u8; 32]` cannot be a value of a log message
    //~ also: not for the log
    //~ also: Keys and user data do not belong in it
}
