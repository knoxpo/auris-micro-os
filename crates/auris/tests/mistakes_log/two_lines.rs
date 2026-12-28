fn main() {
    auris::log::warn!("one\ntwo");
    //~ error at `"one\ntwo"`: a log message is one line, without control characters
}
