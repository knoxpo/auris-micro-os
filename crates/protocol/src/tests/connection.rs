//! Who may ask for what, in which order it is checked, and that each request gets one answer.

use std::num::NonZeroU32;

use super::everything;
use super::everything::{
    Command, Grown, GrownReply, LEASE_HORN, LEASE_MOTOR, Nothing, Numbers, NumbersReply, Place,
    Texts,
};
use auris_protocol::auris::{
    Device, Done, Ended, GetDevice, Hello, Prove, Reason, Request, Role, SetName, Welcome,
};
use auris_protocol::{
    Answer, Changed, Connection, Message, Received, Requests, Why, limits, write,
};

const MINE: [u8; 2] = everything::VERSION;

fn bytes<M: Message>(number: u16, message: &M) -> Vec<u8> {
    write(number, message, &mut [0; 1024]).unwrap().to_vec()
}

fn hello(protocol: [u8; 2], schema: [u8; 2]) -> Hello {
    Hello {
        protocol,
        schema,
        largest: 512,
    }
}

fn connection() -> Connection {
    Connection::new(1, MINE, Role::None)
}

fn say_hello(phone: &mut Connection, protocol: [u8; 2], schema: [u8; 2]) -> Vec<u8> {
    match ask(phone, &bytes(1, &hello(protocol, schema))) {
        Received::Answer(answer) => answer.to_vec(),
        other => panic!("{other:?}"),
    }
}

fn proved(role: Role) -> Connection {
    let mut phone = connection();
    say_hello(&mut phone, [1, 0], MINE);
    phone.verify_without_proof_in_a_test(role);
    phone
}

fn ask<'a>(phone: &mut Connection, message: &'a [u8]) -> Received<'a, Command<'a>> {
    phone.receive(message, |_| Some(NonZeroU32::MIN))
}

fn no(group: u8, number: u16, reason: Reason) -> Received<'static, Command<'static>> {
    let wait = if reason == Reason::Busy { 100 } else { 0 };
    Received::Answer(Answer::refused(group, number, reason.into(), wait))
}

/// Every group and kind that this device knows.
fn known() -> impl Iterator<Item = (u8, u8)> {
    let all = (0..=255).flat_map(|group| (0..=255).map(move |kind| (group, kind)));
    all.filter(|&(group, kind)| {
        Request::rule(group, kind).is_some() || Command::rule(group, kind).is_some()
    })
}

const HELLO: (u8, u8) = (Hello::GROUP, Hello::KIND);
const PROVE: (u8, u8) = (Prove::GROUP, Prove::KIND);

#[test]
fn nothing_works_without_a_proof() {
    let mut count = 0;
    let all: Vec<_> = known().collect();
    for group in 0..=255 {
        for kind in (0..=255).filter(|kind| (group, *kind) != HELLO) {
            count += 1;
            let message = [group, kind, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            let known = all.contains(&(group, kind));
            let mut phone = connection();
            let reason = if known {
                Reason::NotProved
            } else {
                Reason::Unknown
            };
            assert_eq!(ask(&mut phone, &message), no(group, 5, reason), "no Hello");

            say_hello(&mut phone, [1, 0], MINE);
            // The one that brings the proof. An empty one is a mistake of the phone.
            if (group, kind) == PROVE {
                let got = ask(&mut phone, &[1, 1, 5, 0, 0, 0]);
                assert!(matches!(got, Received::Prove(_, [])));
                continue;
            }
            let reason = if known {
                Reason::NotProved
            } else {
                Reason::Unknown
            };
            assert_eq!(ask(&mut phone, &message), no(group, 5, reason), "no proof");
        }
    }
    assert_eq!(count, 65_535);
    // Hello and Prove, six of Auris, and six commands.
    assert_eq!(all.len(), 2 + 6 + 6);
}

#[test]
fn the_remembered_role_allows_nothing() {
    let mut phone = Connection::new(1, MINE, Role::Owner);
    let welcome = say_hello(&mut phone, [1, 0], MINE);
    assert!(!phone.is_proved());
    let remembered = Role::Owner;
    let expected = Welcome {
        protocol: [1, 0],
        schema: MINE,
        largest: 512,
        remembered,
    };
    assert_eq!(welcome, bytes(1, &expected));
    assert_eq!(
        ask(&mut phone, &bytes(2, &GetDevice)),
        no(1, 2, Reason::NotProved)
    );
    let place = Changed {
        revision: 1,
        record: PLACE,
    };
    assert_eq!(phone.tell(&place, &mut [0; 99]), Err(Why::NotAllowed));
}

const PLACE: Place = Place {
    at: [1, -1],
    label: "",
    moving: false,
};

#[test]
fn a_verified_phone_needs_a_role_and_a_hello() {
    let mut phone = connection();
    phone.verify_without_proof_in_a_test(Role::Owner);
    assert!(phone.is_proved());
    assert_eq!(
        ask(&mut phone, &bytes(2, &GetDevice)),
        no(1, 2, Reason::NotProved)
    );
}

#[test]
fn a_user_may_not_do_what_only_the_owner_may() {
    for (group, kind) in known().filter(|id| *id != HELLO && *id != PROVE) {
        let rule = Request::rule(group, kind)
            .or(Command::rule(group, kind))
            .unwrap();
        // Without fields, so that whoever passes the role is stopped there or taken.
        let message = [group, kind, 5, 0];
        let refused = no(group, 5, Reason::NotAllowed);
        let user = ask(&mut proved(Role::User), &message) == refused;
        assert_eq!(user, rule.role == Role::Owner, "{group:#x} {kind}");
        assert_ne!(ask(&mut proved(Role::Owner), &message), refused);
    }
    let owner: Vec<_> = known()
        .filter(|&(g, k)| {
            let rule = Request::rule(g, k).or(Command::rule(g, k));
            rule.unwrap().role == Role::Owner
        })
        .collect();
    assert_eq!(owner, [(1, 3), (1, 4), (0x40, 2), (0x40, 5)]);
}

#[test]
fn versions() {
    // Another minor version works, in both directions.
    for minor in [0, 9] {
        let mut phone = connection();
        say_hello(&mut phone, [1, minor], [MINE[0], minor]);
        phone.verify_without_proof_in_a_test(Role::User);
        assert!(matches!(
            ask(&mut phone, &bytes(2, &GetDevice)),
            Received::Auris(..)
        ));
        assert!(matches!(
            ask(&mut phone, &[0x40, 3, 3, 0, 1]),
            Received::Product(..)
        ));
    }

    // Another schema: only Auris itself.
    let mut phone = connection();
    say_hello(&mut phone, [1, 0], [MINE[0] + 1, 0]);
    phone.verify_without_proof_in_a_test(Role::Owner);
    for group in 0x40..=0x42 {
        let message = [group, 3, 2, 0, 1];
        assert_eq!(ask(&mut phone, &message), no(group, 2, Reason::Version));
    }
    assert!(matches!(
        ask(&mut phone, &bytes(3, &GetDevice)),
        Received::Auris(..)
    ));
    let place = Changed {
        revision: 1,
        record: PLACE,
    };
    assert_eq!(phone.tell(&place, &mut [0; 99]), Err(Why::NotAllowed));
    assert!(phone.tell(&Ended { scope: 1 }, &mut [0; 99]).is_ok());

    // Another protocol: only Hello, whatever follows the versions in it.
    let mut phone = connection();
    let welcome = say_hello(&mut phone, [1, 0], MINE);
    let mut phone = connection();
    let other = [0, 1, 1, 0, 2, 0, 1, 0];
    match ask(&mut phone, &other) {
        Received::Answer(answer) => assert_eq!(*answer, welcome[..]),
        other => panic!("{other:?}"),
    }
    phone.verify_without_proof_in_a_test(Role::Owner);
    assert_eq!(
        ask(&mut phone, &bytes(2, &GetDevice)),
        no(1, 2, Reason::Version)
    );
    assert_eq!(
        ask(&mut phone, &[0x77, 1, 2, 0]),
        no(0x77, 2, Reason::Version)
    );
    // An app that also speaks this version tries again.
    say_hello(&mut phone, [1, 0], MINE);
    assert!(matches!(
        ask(&mut phone, &bytes(2, &GetDevice)),
        Received::Auris(..)
    ));
}

#[test]
fn only_one_hello_counts() {
    let mut phone = proved(Role::User);
    let again = bytes(9, &hello([2, 0], MINE));
    assert_eq!(ask(&mut phone, &again), no(0, 9, Reason::NotNow));
    assert!(matches!(
        ask(&mut phone, &bytes(2, &GetDevice)),
        Received::Auris(..)
    ));
    // One that is wrong does not count at all.
    let mut phone = connection();
    let mut short = bytes(3, &hello([1, 0], MINE));
    short.pop();
    assert_eq!(ask(&mut phone, &short), no(0, 3, Reason::Malformed));
    let small = [0, 1, 3, 0, 1, 0, 2, 0, 127, 0];
    assert_eq!(ask(&mut phone, &small), no(0, 3, Reason::OutOfRange));
    say_hello(&mut phone, [1, 0], MINE);
}

#[test]
fn headers_that_are_wrong() {
    let mut phone = proved(Role::Owner);
    for length in 0..4 {
        let got = ask(&mut phone, &[0x40, 3, 1, 0][..length]);
        assert_eq!(got, no(0, 0, Reason::Malformed));
    }
    // Nobody can answer the number 0.
    assert_eq!(
        ask(&mut phone, &[0x40, 3, 0, 0, 1]),
        no(0x40, 0, Reason::Malformed)
    );
    let mut long = vec![0; limits::MESSAGE + 1];
    long[..5].copy_from_slice(&[0x40, 3, 7, 0, 1]);
    assert_eq!(ask(&mut phone, &long), no(0x40, 7, Reason::TooLarge));
}

/// The number, then role, then fields, then lease, then room. Each message fails in all that follows, too.
#[test]
fn the_order_of_the_checks() {
    let mut user = proved(Role::User);
    let mut owner = proved(Role::Owner);
    let nothing = |phone: &mut Connection, message: &[u8]| match phone
        .receive::<Command>(message, |_| None)
    {
        Received::Answer(answer) => answer[4],
        other => panic!("{other:?}"),
    };
    for number in 1..=4 {
        let message = [0x40, 3, number, 0, 1];
        let taken = ask(&mut owner, &message);
        assert!(matches!(taken, Received::Product(..)));
    }
    let waits = [0x40, 2, 4, 0, 41];
    assert_eq!(nothing(&mut owner, &waits), Reason::Malformed as u8);
    let short = [0x40, 2, 9, 0, 41];
    assert_eq!(nothing(&mut user, &short), Reason::NotAllowed as u8);
    assert_eq!(nothing(&mut owner, &short), Reason::Malformed as u8);
    let long = [&[0x40, 2, 9, 0, 41][..], &[b'a'; 41], &[0, 0]].concat();
    assert_eq!(nothing(&mut owner, &long), Reason::OutOfRange as u8);
    let title = Texts {
        title: "a",
        data: &[],
    };
    let good = bytes(9, &title);
    assert_eq!(nothing(&mut owner, &good), Reason::NeedsLease as u8);
    assert_eq!(ask(&mut owner, &good), no(0x40, 9, Reason::Busy));
}

/// The number is checked first, so whatever else is wrong with the message, the answer is the same.
#[test]
fn a_number_that_still_waits_is_malformed() {
    let mut phone = proved(Role::User);
    let _ticket = match ask(&mut phone, &bytes(7, &GetDevice)) {
        Received::Auris(ticket, _) => ticket,
        other => panic!("{other:?}"),
    };
    let title = Texts {
        title: "",
        data: &[],
    };
    let messages = [
        (bytes(7, &GetDevice), "nothing else"),
        (bytes(7, &hello([1, 0], MINE)), "a second Hello"),
        (vec![0x40, 99, 7, 0], "the kind"),
        (bytes(7, &title), "the role"),
        (vec![0x40, 1, 7, 0], "the length of the fields"),
        (vec![1, 2, 7, 0], "the length of the fields"),
        (vec![0x40, 126, 7, 0, 2], "the fields"),
    ];
    for (message, wrong) in messages {
        let got: Received<Command> = phone.receive(&message, |_| panic!("asked for a lease"));
        assert_eq!(got, no(message[0], 7, Reason::Malformed), "{wrong}");
    }
    // The same with a missing lease.
    let mut owner = proved(Role::Owner);
    let _ticket = ask(&mut owner, &bytes(7, &GetDevice));
    let message = bytes(7, &title);
    let got: Received<Command> = owner.receive(&message, |_| None);
    assert_eq!(got, no(0x40, 7, Reason::Malformed));
    // Another number shows that the lease would have been missing.
    let message = bytes(8, &title);
    let got: Received<Command> = owner.receive(&message, |_| None);
    assert_eq!(got, no(0x40, 8, Reason::NeedsLease));
}

#[test]
fn the_lease_of_the_command_is_asked_for() {
    let mut phone = proved(Role::Owner);
    let title = Texts {
        title: "",
        data: &[],
    };
    for held in [LEASE_HORN, LEASE_MOTOR] {
        let message = bytes(5, &title);
        let got: Received<Command> =
            phone.receive(&message, |scope| (scope == held).then_some(NonZeroU32::MIN));
        assert_eq!(matches!(got, Received::Product(..)), held == LEASE_MOTOR);
    }
    // One without a lease does not ask.
    let got: Received<Command> = phone.receive(&[0x40, 5, 6, 0], |_| panic!("asked"));
    assert!(matches!(
        got,
        Received::Product(_, Command::Nothing(Nothing))
    ));
}

#[test]
fn every_request_gets_one_answer() {
    let mut phone = proved(Role::Owner);
    let mut out = [0; 512];
    let mut tickets = Vec::new();
    for number in 1..=limits::OPEN as u16 {
        match ask(&mut phone, &bytes(number, &GROWN)) {
            Received::Product(ticket, Command::Grown(got)) => {
                assert_eq!(got, GROWN);
                tickets.push(ticket);
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(
        ask(&mut phone, &bytes(5, &GROWN)),
        no(0x40, 5, Reason::Busy)
    );
    // In another order.
    let third = tickets.remove(2);
    let reply = phone.reply(third, &GrownReply, &mut out).unwrap();
    assert_eq!(reply, [0x40, 131, 3, 0]);
    let first = tickets.remove(0);
    let answer = phone.refuse(first, 200, 7).unwrap();
    assert_eq!(*answer, [0x40, 255, 1, 0, 200, 7, 0, 0, 0]);
    // A number that still waits is taken, and one with an answer is free again.
    assert_eq!(
        ask(&mut phone, &bytes(2, &GROWN)),
        no(0x40, 2, Reason::Malformed)
    );
    assert!(matches!(
        ask(&mut phone, &bytes(3, &GROWN)),
        Received::Product(..)
    ));
}

const GROWN: Grown = Grown {
    first: 1,
    second: 2,
    third: everything::Colour::Red,
    fourth: "x",
    fifth: &[1],
    sixth: [1, 2],
    seventh: false,
};

#[test]
fn a_reply_that_cannot_be_sent_leaves_the_request_open() {
    let mut phone = connection();
    let small = Hello {
        largest: 128,
        ..hello([1, 0], MINE)
    };
    let _ = ask(&mut phone, &bytes(1, &small));
    phone.verify_without_proof_in_a_test(Role::User);
    let mut out = [0; 512];
    let numbers = Numbers {
        on: true,
        a: 5,
        b: 300,
        c: 0,
        d: 0,
        e: 0,
        f: -7,
        side: everything::Side::Left,
    };
    let numbers = bytes(5, &numbers);
    let Received::Product(ticket, _) = ask(&mut phone, &numbers) else {
        panic!("not taken");
    };
    let not = phone.reply(ticket, &GrownReply, &mut out).unwrap_err();
    assert_eq!(not.why, Why::WrongReply);
    let long = NumbersReply {
        sum: 1,
        note: "123456",
    };
    let not = phone.reply(not.ticket, &long, &mut out).unwrap_err();
    assert_eq!(not.why, Why::Limit);
    let fits = NumbersReply {
        note: "12345",
        ..long
    };
    let not = phone.reply(not.ticket, &fits, &mut out[..13]).unwrap_err();
    assert_eq!(not.why, Why::TooLarge);
    assert!(phone.refuse(not.ticket, Reason::Failed, 0).is_some());

    // What the phone takes at most counts as well. No schema here makes such a long message.
    struct Long;
    impl auris_protocol::Encode for Long {
        fn encode(&self, to: &mut auris_protocol::Writer<'_>) {
            to.put(&[0_u8; 125]);
        }
    }
    impl Message for Long {
        const GROUP: u8 = 0;
        const KIND: u8 = 200;
        const MOST: usize = 129;
    }
    assert_eq!(phone.tell(&Long, &mut out), Err(Why::TooLarge));
}

#[test]
fn a_ticket_of_an_earlier_connection_answers_nothing() {
    let mut out = [0; 512];
    let ticket = |phone: &mut Connection| match ask(phone, &[1, 3, 5, 0, 0]) {
        Received::Auris(ticket, Request::SetName(SetName { name: "" })) => ticket,
        other => panic!("{other:?}"),
    };
    let old = ticket(&mut proved(Role::Owner));
    let older = ticket(&mut proved(Role::Owner));
    let mut phone = Connection::new(2, MINE, Role::Owner);
    say_hello(&mut phone, [1, 0], MINE);
    phone.verify_without_proof_in_a_test(Role::Owner);
    // It even uses the same number.
    let new = ticket(&mut phone);
    assert_eq!(
        phone.reply(old, &Done, &mut out).unwrap_err().why,
        Why::Gone
    );
    assert!(phone.refuse(older, Reason::Failed, 0).is_none());
    assert_eq!(phone.reply(new, &Done, &mut out), Ok(&[1, 132, 5, 0][..]));
}

#[test]
fn a_device_answers_with_who_it_is() {
    let mut phone = proved(Role::User);
    let Received::Auris(ticket, Request::GetDevice(_)) = ask(&mut phone, &[1, 2, 5, 0]) else {
        panic!("not taken");
    };
    let device = Device {
        id: [7; 16],
        product: "lamp",
        name: "",
        firmware: [1, 2, 3],
    };
    let mut out = [0; 512];
    let reply = phone.reply(ticket, &device, &mut out).unwrap();
    let fields = [&[7; 16][..], b"\x04lamp\0", &[1, 0, 2, 0, 3, 0]].concat();
    assert_eq!(reply, [&[1, 131, 5, 0][..], &fields].concat());
}

#[test]
fn a_proof_is_never_shown() {
    let proof = &[0x5E, 0xC2, 0xE7][..];
    assert_eq!(format!("{:?}", Prove { proof }), "Prove(..)");
    assert_eq!(
        format!("{:?}", Request::Prove(Prove { proof })),
        "Prove(Prove(..))"
    );
}
