fn main() {
    let line = String::from("what somebody has typed");
    let typed = line.as_str();
    //~ error at `line`: `line` does not live long enough
    auris::log::info!("got {typed}");
}
