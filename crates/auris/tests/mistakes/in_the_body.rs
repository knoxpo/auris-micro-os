#![no_main]

#[auris::main(priority = 5, stack = 4096)]
fn main(cx: auris::ThreadCx) -> ! {
    cx.slep(1);
    //~ error at `slep`: no method named `slep` found for struct `ThreadCx` in the current scope
    loop {}
}
