//! Tests that need a phone with a role. They are inside the package, because
//! `Verified::without_proof_in_a_test` is not in any program.

mod app;
mod connection;
mod damaged;
mod lease;
mod proposal;
mod simulation;
mod state;
mod telemetry;

#[rustfmt::skip]
#[path = "../../tests/everything/messages.rs"]
#[allow(dead_code)]
mod everything;
#[rustfmt::skip]
#[path = "../../tests/fan/messages.rs"]
#[allow(dead_code)]
mod fan;
#[rustfmt::skip]
#[path = "../../tests/lamp/messages.rs"]
#[allow(dead_code)]
mod lamp;

use auris_protocol::auris::{Hello, Role};
use auris_protocol::{Connection, Message, Received, Ticket, Verified, write};

/// The same numbers each time.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 32) as u32
    }

    fn below(&mut self, end: usize) -> usize {
        self.next() as usize % end
    }
}

fn bytes<M: Message>(number: u16, message: &M) -> Vec<u8> {
    write(number, message, &mut [0; 1024]).unwrap().to_vec()
}

/// A phone that has said Hello, with this version of the messages of the fan.
fn stranger(id: u32, schema: [u8; 2]) -> Connection {
    let mut phone = Connection::new(id, fan::VERSION, Role::None);
    let hello = Hello {
        protocol: [1, 0],
        schema,
        largest: 512,
    };
    let hello = bytes(1, &hello);
    let received = phone.receive::<fan::Command>(&hello, |_| false);
    assert!(matches!(received, Received::Answer(_)));
    phone
}

fn user(id: u32) -> Connection {
    let mut phone = stranger(id, fan::VERSION);
    phone.verify(Verified::without_proof_in_a_test(Role::User));
    phone
}

/// The ticket for a request to Auris.
fn ticket<M: Message>(phone: &mut Connection, number: u16, request: &M) -> Ticket {
    match phone.receive::<fan::Command>(&bytes(number, request), |_| false) {
        Received::Auris(ticket, _) => ticket,
        other => panic!("{other:?}"),
    }
}
