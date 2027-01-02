//! What a connection does with a proof, and what is sealed after it. Here the keys are made up. Those of real proofs
//! are in the tests of the `auris` package.

use super::{bytes, fan, stranger, ticket};
use auris_protocol::auris::{Continue, GetDevice, Hello, Prove, Proved, Reason, Role};
use auris_protocol::{
    Answer, Broken, Characteristic, Connection, Frames, Joiner, MAX_FRAME, Received, Ticket,
    Verified, Why, limits,
};
use auris_seal::{Keys, Sealing, Side};

fn verified(role: Role) -> Verified {
    Verified {
        role,
        from_app: [1; 16],
        from_device: [2; 16],
    }
}

/// The other end of the same connection.
fn app() -> Sealing {
    let mut app = Sealing::new();
    let (from_app, from_device) = (&mut [1; 16], &mut [2; 16]);
    let keys = Keys {
        from_app,
        from_device,
    };
    app.start(Side::App, keys).unwrap();
    app
}

fn prove(phone: &mut Connection, number: u16, proof: &[u8]) -> Result<Ticket, Answer> {
    match phone.receive::<fan::Command>(&bytes(number, &Prove { proof }), |_| None) {
        Received::Prove(ticket, got) => {
            assert_eq!(got, proof);
            Ok(ticket)
        }
        Received::Answer(answer) => Err(answer),
        other => panic!("{other:?}"),
    }
}

fn no(number: u16, reason: Reason) -> Answer {
    Answer::refused(1, number, reason.into(), 0)
}

#[test]
fn each_part_waits_for_the_answer_to_the_one_before() {
    let mut phone = stranger(1, fan::VERSION);
    let mut out = [0; 200];
    let first = prove(&mut phone, 2, &[0]).unwrap();
    assert_eq!(prove(&mut phone, 3, &[1]), Err(no(3, Reason::NotNow)));
    let next = phone.go_on(first, &[0, 7], &mut out).unwrap();
    assert_eq!(next, bytes(2, &Continue { proof: &[0, 7] }));

    // After a refusal it may begin again.
    let second = prove(&mut phone, 4, &[1]).unwrap();
    let refusal = phone.refuse(second, Reason::Closed, 0);
    assert_eq!(refusal, Some(no(4, Reason::Closed)));
    let third = prove(&mut phone, 4, &[1]).unwrap();
    assert!(!phone.is_proved() && !phone.is_sealed());
    let done = phone.proved(third, &mut verified(Role::User)).unwrap();
    assert_eq!(done[..], bytes(4, &Proved { role: Role::User }));
    assert!(phone.is_proved() && phone.is_sealed());
    // Once is enough. Nobody becomes the owner by a second proof in the same connection.
    assert_eq!(prove(&mut phone, 5, &[0]), Err(no(5, Reason::NotNow)));
}

#[test]
fn a_part_that_is_too_long_is_refused() {
    let mut phone = stranger(1, fan::VERSION);
    let mut long = bytes(2, &Prove { proof: &[7; 256] });
    long[4..6].copy_from_slice(&257_u16.to_le_bytes());
    long.push(7);
    let got = phone.receive::<fan::Command>(&long, |_| None);
    assert_eq!(got, Received::Answer(no(2, Reason::OutOfRange)));
    assert!(prove(&mut phone, 2, &[7; 256]).is_ok());
}

#[test]
fn a_proof_of_nothing_gives_nothing() {
    let nobody: [fn() -> Verified; 3] = [
        Verified::nobody,
        || Verified {
            from_app: [0; 16],
            ..verified(Role::Owner)
        },
        || Verified {
            role: Role::None,
            ..verified(Role::Owner)
        },
    ];
    for make in nobody {
        let mut phone = stranger(1, fan::VERSION);
        let ticket = prove(&mut phone, 2, &[1]).unwrap();
        assert_eq!(phone.proved(ticket, &mut make()), Err(Broken));
        assert!(!phone.is_proved());
    }
    // A ticket for something else, or from another connection.
    let mut phone = stranger(1, fan::VERSION);
    let ticket = prove(&mut stranger(2, fan::VERSION), 2, &[1]).unwrap();
    assert_eq!(
        phone.proved(ticket, &mut verified(Role::Owner)),
        Err(Broken)
    );
    assert!(!phone.is_proved());
}

fn proved(role: Role) -> (Connection, Sealing) {
    let mut phone = stranger(1, fan::VERSION);
    let ticket = prove(&mut phone, 2, &[1]).unwrap();
    let mut verified = verified(role);
    phone.proved(ticket, &mut verified).unwrap();
    assert_eq!(format!("{verified:?}"), "Verified(None)");
    assert_eq!([verified.from_app, verified.from_device], [[0; 16]; 2]);
    (phone, app())
}

#[test]
fn both_ends_read_each_other_and_nobody_else() {
    let (mut phone, mut app) = proved(Role::User);
    let mut out = [0; limits::MESSAGE];
    for number in 3..20 {
        let request = bytes(number, &GetDevice);
        let sealed = app.seal(Characteristic::Request, &request, &mut out);
        let mut sealed = sealed.unwrap().to_vec();
        assert_eq!(phone.open(&mut sealed), Ok(&request[..]));
        let (one, two) = (bytes(number, &GetDevice), bytes(number + 1, &GetDevice));
        for (on, text) in [
            (Characteristic::Reply, one),
            (Characteristic::Telemetry, two),
        ] {
            let mut sealed = phone.seal(on, &text, &mut out).unwrap().to_vec();
            assert_eq!(app.open(on, &mut sealed), Ok(&text[..]));
        }
    }
}

#[test]
fn after_one_fault_nothing_is_left() {
    let wrong: [fn(&mut Vec<u8>); 4] = [
        |sealed| sealed[5] ^= 1,
        |sealed| sealed[0] += 1,
        |sealed| sealed.truncate(sealed.len() - 1),
        |sealed| *sealed = bytes(3, &GetDevice),
    ];
    for change in wrong {
        let (mut phone, mut app) = proved(Role::Owner);
        let mut out = [0; limits::MESSAGE];
        let _waits = ticket_in(&mut phone);
        let sealed = app.seal(Characteristic::Request, &bytes(3, &GetDevice), &mut out);
        let good = sealed.unwrap().to_vec();
        let mut bad = good.clone();
        change(&mut bad);
        assert_eq!(phone.open(&mut bad), Err(Broken));
        assert_eq!(phone.open(&mut good.clone()), Err(Broken));
        is_over(&mut phone);
    }
    // The device cannot seal something. That is a mistake of ours, and the app would miss a message.
    let (mut phone, _) = proved(Role::Owner);
    let mut out = [0; 99];
    let sealed = phone.seal(Characteristic::Reply, &[], &mut out);
    assert_eq!(sealed, Err(Broken));
    is_over(&mut phone);
}

fn ticket_in(phone: &mut Connection) -> Ticket {
    ticket(phone, 9, &GetDevice)
}

fn is_over(phone: &mut Connection) {
    assert!(!phone.is_proved());
    assert!(phone.start().is_none());
    let mut out = [0; 99];
    let sealed = phone.seal(Characteristic::Reply, &[1], &mut out);
    assert_eq!(sealed, Err(Broken));
    let request = bytes(9, &GetDevice);
    let got = phone.receive::<fan::Command>(&request, |_| None);
    assert_eq!(got, Received::Answer(no(9, Reason::NotProved)));
    // It cannot begin again either. That needs a new connection.
    let hello = Hello {
        protocol: [1, 0],
        schema: fan::VERSION,
        largest: 512,
    };
    let hello = bytes(10, &hello);
    let got = phone.receive::<fan::Command>(&hello, |_| None);
    let refused = Answer::refused(0, 10, Reason::NotProved.into(), 0);
    assert_eq!(got, Received::Answer(refused));
    let told = phone.tell(&Proved { role: Role::User }, &mut out);
    assert_eq!(told, Err(Why::NotAllowed));
}

#[test]
fn a_message_leaves_room_for_the_seal() {
    let mut phone = Connection::new(1, fan::VERSION, Role::None);
    let hello = Hello {
        protocol: [1, 0],
        schema: fan::VERSION,
        largest: 128,
    };
    let _ = phone.receive::<fan::Command>(&bytes(1, &hello), |_| None);
    let ticket = prove(&mut phone, 2, &[1]).unwrap();
    phone.proved(ticket, &mut verified(Role::User)).unwrap();
    let (mut most, mut out) = (0, [0; 512]);
    for length in 0..200 {
        let proof = &vec![7; length][..];
        if let Ok(told) = phone.tell(&Continue { proof }, &mut out) {
            most = told.len();
        }
    }
    assert_eq!(most, 128 - limits::SEAL);
}

#[test]
fn both_proofs_get_the_hello_that_counts() {
    let mut phone = Connection::new(1, fan::VERSION, Role::None);
    assert!(phone.start().is_none());
    let hello = |protocol| {
        let (schema, largest) = (fan::VERSION, 512);
        Hello {
            protocol,
            schema,
            largest,
        }
    };
    let _ = phone.receive::<fan::Command>(&bytes(1, &hello([9, 0])), |_| None);
    assert!(phone.start().is_none(), "another protocol");
    // A later version has more fields. Every byte of them is in the proof.
    for length in [limits::HELLO - 10, limits::HELLO - 9] {
        let mut phone = Connection::new(1, fan::VERSION, Role::None);
        let mut long = bytes(7, &hello([1, 3]));
        long.extend((0..length).map(|n| n as u8));
        let Received::Answer(answer) = phone.receive::<fan::Command>(&long, |_| None) else {
            panic!("no answer");
        };
        if long.len() > limits::HELLO {
            let too_large = Answer::refused(0, 7, Reason::TooLarge.into(), 0);
            assert_eq!(answer, too_large);
            assert!(phone.start().is_none());
        } else {
            assert_eq!(phone.start(), Some((&long[..], &answer[..])));
        }
    }
}

#[test]
fn after_the_proof_only_sealed_frames_count() {
    let message: Vec<u8> = (0..100).collect();
    let cut = |frames: Option<Frames<'_>>| {
        let (mut frames, mut all) = (frames.unwrap(), Vec::new());
        while let Some(frame) = frames.next(&mut [0; MAX_FRAME]) {
            all.push(frame.to_vec());
        }
        all
    };
    let open = cut(Frames::new(&message, 40));
    let sealed = cut(Frames::sealed(&message, 40));
    assert_eq!([open[0][0], sealed[0][0]], [0x80, 0xC0]);
    assert_eq!(open[1..], sealed[1..]);

    let mut joiner = Joiner::<{ limits::MESSAGE }>::new();
    assert!(joiner.put(&sealed[0], 0).is_err());
    assert_eq!(joiner.put(&open[0], 0), Ok(None));
    joiner.only_sealed();
    // The rest of a message from before the proof belongs to nothing.
    assert!(joiner.put(&open[1], 0).is_err());
    assert!(joiner.put(&open[0], 0).is_err());
    for (n, frame) in sealed.iter().enumerate() {
        let whole = joiner.put(frame, 0).unwrap();
        assert_eq!(whole.is_some(), n + 1 == sealed.len());
    }
    assert_eq!(joiner.message_mut().unwrap(), message);
    joiner.clear();
    assert_eq!(joiner.message(), None);
}
