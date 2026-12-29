fn main() {
    auris::log::info!("tank {}", 2, 61 + 1);
    //~ error at `61 + 1`: the text has no `{}` for this value
}
