#![no_main]

static SUPERVISOR: auris::Supervisor = auris::Supervisor::new(&[]);

#[auris::main(priority = 5, stack = 4096, supervisor = Some(SUPERVISOR))]
//~ error at `Some`: only a name can stand here, such as `supervisor = SUPERVISOR`
fn main(_: auris::ThreadCx) -> ! { loop {} }
