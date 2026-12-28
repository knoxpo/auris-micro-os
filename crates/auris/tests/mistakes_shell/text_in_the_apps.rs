#![no_main]
#![allow(unused)]
use auris::{ThreadCx, shell::{self, Out}};

pub static COMMANDS: &shell::Commands = shell::apps!["lights"];
//~ error at `shell::apps!["lights"]`: only names can stand here, such as `shell::apps![lights::SHELL, heater::SHELL]`
