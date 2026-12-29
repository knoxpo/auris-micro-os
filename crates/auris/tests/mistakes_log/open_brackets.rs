fn main() {
    auris::log::info!("a {", 5);
    //~ error at `"a {"`: a `{` has no `}`. For the sign itself, write `{{`
    auris::log::info!("a }");
    //~ error at `"a }"`: a `}` has no `{`. For the sign itself, write `}}`
}
