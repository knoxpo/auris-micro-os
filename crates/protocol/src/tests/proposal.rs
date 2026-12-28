//! Every example in bytes of proposals/connect-protocol.md, as this package writes and reads it. The
//! bytes come from the proposal itself, so the two cannot disagree.

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use super::lamp;
use super::lamp::{Command, LEASE_LIGHT, Light, Mode, SetLight, SetLightReply, Supply};
use auris_protocol::auris::{
    Given, Hello, Reason, Refused, Request, Role, SetName, Sync, Synced, Take, Welcome,
};
use auris_protocol::{
    Answer, Changed, Connection, Frames, Header, Joiner, Message, Reading, Received, Verified,
    write,
};

const PROPOSAL: &str = include_str!("../../../../proposals/connect-protocol.md");

fn unhex(text: &str) -> Vec<u8> {
    let bytes = text.split_whitespace();
    bytes.map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
}

/// Name and bytes of every ```hex block.
fn examples() -> BTreeMap<&'static str, Vec<u8>> {
    let blocks = PROPOSAL.split("```hex ").skip(1);
    let blocks = blocks.map(|block| {
        let (name, rest) = block.split_once('\n').unwrap();
        (name, unhex(rest.split_once("```").unwrap().0))
    });
    blocks.collect()
}

/// The frames of an example, joined.
fn message(names: &[&str]) -> Vec<u8> {
    let examples = examples();
    let mut joiner = Joiner::<512>::new();
    let (last, before) = names.split_last().unwrap();
    for name in before {
        assert_eq!(joiner.put(&examples[name], 0), Ok(None), "{name}");
    }
    joiner.put(&examples[last], 0).unwrap().unwrap().to_vec()
}

/// This package cuts the message into exactly the frames of the example, with an MTU of 23.
fn check_frames(message: &[u8], names: &[&str]) {
    let mut frames = Frames::new(message, 20).unwrap();
    let mut out = [0; 244];
    for name in names {
        assert_eq!(frames.next(&mut out), Some(&examples()[name][..]), "{name}");
    }
    assert_eq!(frames.next(&mut out), None);
}

fn check<M: Message>(number: u16, value: &M, names: &[&str]) {
    let mut out = [0; 512];
    let written = write(number, value, &mut out).unwrap();
    assert_eq!(written, message(names), "{names:?}");
    check_frames(written, names);
}

fn owner() -> Connection {
    let mut phone = Connection::new(1, lamp::VERSION, Role::Owner);
    let hello = message(&["hello"]);
    let welcome = Received::<Command>::Answer(answer(&["welcome"]));
    assert_eq!(phone.receive(&hello, |_| None), welcome);
    phone.verify(Verified::without_proof_in_a_test(Role::Owner));
    phone
}

/// The short message with these bytes.
fn answer(names: &[&str]) -> Answer {
    let message = message(names);
    let (header, fields) = Header::split(&message).unwrap();
    if header.kind == Refused::KIND {
        let wait = u32::from_le_bytes(fields[1..5].try_into().unwrap());
        return Answer::refused(header.group, header.number, fields[0], wait);
    }
    // Only a connection makes the others.
    let mut phone = Connection::new(1, lamp::VERSION, Role::Owner);
    match phone.receive::<Command>(&self::message(&["hello"]), |_| None) {
        Received::Answer(answer) => {
            assert_eq!(*answer, message[..]);
            answer
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_example_has_a_test() {
    let names: Vec<_> = examples().into_keys().collect();
    let tested = [
        "adv",
        "busy",
        "given",
        "hello",
        "out-of-range",
        "set-light",
        "set-light-old",
        "set-light-reply",
        "set-name-1",
        "set-name-2",
        "state",
        "sync",
        "synced",
        "take",
        "telemetry",
        "update-part",
        "welcome",
    ];
    assert_eq!(names, tested);
}

#[test]
fn the_schema_is_the_one_of_the_proposal() {
    let schema = PROPOSAL.split("```toml\n").nth(1).unwrap();
    let schema = schema.split_once("```").unwrap().0;
    let own = include_str!("../../tests/lamp/messages.toml");
    assert!(own.ends_with(schema), "the schemas differ");
}

/// This package knows no Bluetooth. The bytes only have to fit the UUID in the same document.
#[test]
fn advertising_holds_the_uuid_of_the_service() {
    let row = PROPOSAL.lines().find(|l| l.starts_with("| `0001` |"));
    let uuid = row.unwrap().split('`').nth(3).unwrap().replace('-', "");
    let mut uuid: Vec<_> = (0..16)
        .map(|at| u8::from_str_radix(&uuid[2 * at..2 * at + 2], 16).unwrap())
        .collect();
    uuid.reverse();
    let before = [2, 1, 6, 17, 7];
    assert_eq!(examples()["adv"], [&before, uuid.as_slice()].concat());
}

#[test]
fn hello_and_welcome() {
    let (protocol, schema, largest) = ([1, 0], [1, 1], 512);
    let hello = Hello {
        protocol,
        schema,
        largest,
    };
    let welcome = Welcome {
        protocol,
        schema,
        largest,
        remembered: Role::Owner,
    };
    check(1, &hello, &["hello"]);
    check(1, &welcome, &["welcome"]);
    owner();
}

#[test]
fn commands_and_their_answers() {
    let command = |fade_ms| SetLight { level: 40, fade_ms };
    check(7, &command(500), &["set-light"]);
    check(7, &SetLightReply, &["set-light-reply"]);

    for (name, fade_ms) in [("set-light", 500), ("set-light-old", 0)] {
        let mut phone = owner();
        let bytes = message(&[name]);
        let holds = |scope| (scope == LEASE_LIGHT).then_some(NonZeroU32::MIN);
        let Received::Product(ticket, got) = phone.receive::<Command>(&bytes, holds) else {
            panic!("{name} was not taken");
        };
        assert_eq!(got, Command::SetLight(command(fade_ms)));
        let mut out = [0; 512];
        let reply = phone.reply(ticket, &SetLightReply, &mut out).unwrap();
        check_frames(reply, &["set-light-reply"]);
    }

    let mut phone = owner();
    let got = phone.receive::<Command>(&[0x40, 1, 8, 0, 200, 0, 0], |_| Some(NonZeroU32::MIN));
    assert_eq!(got, Received::Answer(answer(&["out-of-range"])));
    check_frames(&answer(&["out-of-range"]), &["out-of-range"]);
    let Received::Product(ticket, _) =
        phone.receive::<Command>(&[0x40, 1, 9, 0, 40], |_| Some(NonZeroU32::MIN))
    else {
        panic!("the command was not taken");
    };
    let busy = phone.refuse(ticket, Reason::Busy, 100).unwrap();
    check_frames(&busy, &["busy"]);
}

#[test]
fn a_long_name_in_two_frames() {
    let name = "Reading light by the door";
    let names = ["set-name-1", "set-name-2"];
    check(10, &SetName { name }, &names);
    let bytes = message(&names);
    let mut phone = owner();
    match phone.receive::<Command>(&bytes, |_| None) {
        Received::Auris(_, Request::SetName(got)) => assert_eq!(got.name, name),
        other => panic!("{other:?}"),
    }
}

#[test]
fn state_and_sync() {
    let start = 0xE491_3A5C;
    let sync = Sync {
        start,
        revision: 41,
    };
    let synced = Synced {
        start,
        revision: 42,
    };
    let light = Changed {
        revision: 42,
        record: Light {
            mode: Mode::Steady,
            level: 40,
        },
    };
    check(11, &sync, &["sync"]);
    check(0, &light, &["state"]);
    check(11, &synced, &["synced"]);

    let mut phone = owner();
    let mut out = [0; 512];
    let bytes = message(&["sync"]);
    let Received::Auris(ticket, Request::Sync(got)) = phone.receive::<Command>(&bytes, |_| None)
    else {
        panic!("Sync was not taken");
    };
    assert_eq!(got, sync);
    check_frames(phone.tell(&light, &mut out).unwrap(), &["state"]);
    check_frames(phone.reply(ticket, &synced, &mut out).unwrap(), &["synced"]);
}

#[test]
fn a_lease() {
    let (scope, time) = (LEASE_LIGHT, 5_000);
    check(12, &Take { scope, time }, &["take"]);
    check(12, &Given { scope, time }, &["given"]);
}

#[test]
fn telemetry() {
    let supply = Reading {
        count: 258,
        at_ms: 60_000,
        values: Supply {
            voltage: 3_712,
            temperature: -5,
        },
    };
    check(0, &supply, &["telemetry"]);
}

/// The messages of updates come with M7. Until then, only their header is known here.
#[test]
fn a_part_of_an_update() {
    let bytes = message(&["update-part"]);
    let (header, fields) = Header::split(&bytes).unwrap();
    assert_eq!((header.group, header.kind, header.number), (4, 3, 13));
    let release = 0xCBF4_3926_u32.to_le_bytes();
    let offset = 4_096_u32.to_le_bytes();
    let part = [&release[..], &offset, &[0xDE, 0xAD, 0xBE, 0xEF]].concat();
    assert_eq!(fields, part);
    let refused = Answer::refused(4, 13, Reason::Unknown.into(), 0);
    let got = owner().receive::<Command>(&bytes, |_| Some(NonZeroU32::MIN));
    assert_eq!(got, Received::Answer(refused));
}
