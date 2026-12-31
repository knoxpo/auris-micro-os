fn main() {
    // CHANGE: every C file, all inside `src`. The second list takes options such as `-Isrc/vendor`.
    auris_c::compile(&["src/driver.c"], &[]);
}
