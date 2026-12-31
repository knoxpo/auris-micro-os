fn main() {
    auris::log::info!("tank {} is at {} C", 2);
    //~ error at `"tank {} is at {} C"`: 1 of the `{}` have no value
}
