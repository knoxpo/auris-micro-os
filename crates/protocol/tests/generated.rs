//! The test messages that `auris-schema` makes, for the messages of Auris and two products.

#[rustfmt::skip]
#[path = "auris/messages_test.rs"]
mod auris;
/// Where the test of the messages of Auris looks for them.
mod messages {
    pub use auris_protocol::auris::*;
}

mod lamp {
    #[rustfmt::skip]
    #[path = "../lamp/messages.rs"]
    #[allow(dead_code)]
    pub mod messages;
    #[rustfmt::skip]
    #[path = "../lamp/messages_test.rs"]
    mod messages_test;
}

mod everything {
    #[rustfmt::skip]
    #[path = "../everything/messages.rs"]
    #[allow(dead_code)]
    pub mod messages;
    #[rustfmt::skip]
    #[path = "../everything/messages_test.rs"]
    mod messages_test;
}

mod fan {
    #[rustfmt::skip]
    #[path = "../fan/messages.rs"]
    #[allow(dead_code)]
    pub mod messages;
    #[rustfmt::skip]
    #[path = "../fan/messages_test.rs"]
    mod messages_test;
}
