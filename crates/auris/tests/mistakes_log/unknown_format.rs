fn main() {
    auris::log::info!("{:?}", 5);
    //~ error at `"{:?}"`: the log does not know `{:?}`. It knows `{}`, `{:x}`, `{:#x}`, and a number of digits such as `{:.2}`
    auris::log::info!("{0}", 5);
    //~ error at `"{0}"`: between `{` and `}`, there can only be the name of a variable, not `0`
}
