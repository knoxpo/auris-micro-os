//! Names in the program that the code of the decorators uses too, and threads that a macro makes.
#![deny(warnings, clippy::pedantic, clippy::empty_enums)]
#![allow(non_snake_case, unused, reason = "names that could clash")]

use auris::ThreadCx;

/// The check for too many threads must not end up here.
macro_rules! assert {
    ($($anything:tt)*) => {
        compile_error!("the program's own `assert!`")
    };
}

mod own {
    pub struct Option;
    pub struct Thread;
    pub struct Priority;
}
use own::{Option, Priority, Thread};

#[auris::main(priority = 5, stack = 1024, threads = [STACK, PRIORITY, ENTRY, cx, made])]
fn THREAD(_: ThreadCx) -> ! {
    unreachable!()
}

macro_rules! thread {
    ($visibility:vis $name:ident $argument:ty, $result:ty, $body:block) => {
        #[auris::thread(priority = 1, stack = 1024)]
        $visibility fn $name(_: $argument) -> $result $body
    };
}
thread!(STACK ThreadCx, !, { unreachable!() });
thread!(PRIORITY ThreadCx, !, { unreachable!() });
thread!(ENTRY ThreadCx, !, { unreachable!() });
thread!(cx ThreadCx, !, { unreachable!() });
thread!(pub(crate) made auris::ThreadCx, !, { unreachable!() });

#[test]
fn compiles() {}
