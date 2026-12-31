fn main() {
    let text = "tank";
    auris::log::warn!(text);
    //~ error at `text`: the text of a log message has to stand here, in quotes
}
