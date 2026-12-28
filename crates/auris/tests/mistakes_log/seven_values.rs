fn main() {
    auris::log::info!("{} {} {} {} {} {} {}", 1, 2, 3, 4, 5, 6, 7);
    //~ error at `"{} {} {} {} {} {} {}"`: a log message has at most 6 values
}
