//! Random and damaged bytes. Nothing may panic, and what is taken has to be the one way to write it.
//! The numbers are always the same ones, so a failure can be repeated.

use std::num::NonZeroU32;

use super::Random;
use super::everything;
use auris_protocol::auris::{self, Role};
use auris_protocol::{
    Changed, Connection, Decode, Encode, HEADER, Joiner, Message, Reader, Reading, Received,
    Writer, Wrong,
};

impl Random {
    /// Small numbers come often, since they are lengths, enums and booleans.
    fn byte(&mut self) -> u8 {
        let byte = self.next() as u8;
        if self.below(2) == 0 { byte % 8 } else { byte }
    }

    /// Changes, adds, removes and repeats bytes.
    fn damage(&mut self, bytes: &mut Vec<u8>) {
        for _ in 0..=self.below(3) {
            let at = self.below(bytes.len() + 1);
            match self.below(5) {
                0 => bytes.truncate(at),
                1 => bytes.insert(at, self.byte()),
                2 if at < bytes.len() => drop(bytes.remove(at)),
                3 if at < bytes.len() => bytes[at] ^= 1 << self.below(8),
                _ if at < bytes.len() => bytes[at] = self.byte(),
                _ => bytes.push(self.byte()),
            }
        }
    }
}

/// Reads fields, and writes them again. Returns how it ended.
fn check<'a, M: Encode + Decode<'a> + PartialEq>(bytes: &'a [u8], seen: &mut [u32; 3]) {
    match Reader::new(bytes).value::<M>() {
        Ok(message) => {
            seen[0] += 1;
            let mut out = [0; 1024];
            let mut to = Writer::new(&mut out);
            to.put(&message);
            let written = to.finish().expect("what was read can be written");
            // The rest is from another version: more bytes, or fields that got their default.
            assert!(
                bytes.starts_with(written) || written.starts_with(bytes),
                "{bytes:02X?} became {written:02X?}"
            );
        }
        Err(Wrong::Malformed) => seen[1] += 1,
        Err(Wrong::OutOfRange) => seen[2] += 1,
    }
}

macro_rules! every {
    ($bytes:expr, $seen:expr, $($message:ty),* $(,)?) => {
        $(check::<$message>($bytes, $seen);)*
    };
}

fn every(bytes: &[u8], seen: &mut [u32; 3]) {
    use auris::*;
    every!(
        bytes,
        seen,
        Hello,
        Welcome,
        Refused,
        Prove,
        Continue,
        Proved,
        GetDevice,
        Device,
        SetName,
        ForgetOthers,
        Done,
        Sync,
        Synced,
        Take,
        Release,
        Given,
        Released,
        Ended,
    );
    use everything::*;
    every!(
        bytes,
        seen,
        Numbers,
        NumbersReply,
        Texts,
        TextsReply,
        Lists,
        ListsReply,
        Grown,
        GrownReply,
        OnlyNew,
        OnlyNewReply,
        Nothing,
        NothingReply,
        Changed<Place>,
        Changed<Empty>,
        Reading<Motor>,
        Reading<Debug>,
    );
}

/// The bytes of all good test messages.
fn good() -> Vec<Vec<u8>> {
    let files = [
        include_str!("../../tests/auris/messages_test.rs"),
        include_str!("../../tests/everything/messages_test.rs"),
    ];
    let lines = files.iter().flat_map(|file| file.lines());
    let lines = lines.filter(|line| line.starts_with("    good("));
    let hex = lines.map(|line| line.rsplit('"').nth(1).unwrap());
    let byte = |hex: &str, at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
    hex.map(|hex| (0..hex.len()).step_by(2).map(|at| byte(hex, at)).collect())
        .collect()
}

#[test]
fn every_byte_of_every_message_changed() {
    let mut seen = [0; 3];
    let good = good();
    assert!(good.len() > 60);
    for message in good.iter().filter(|m| m.len() < 120) {
        for at in HEADER..message.len() {
            let own = message[at];
            let near = [
                own ^ 1,
                own ^ 0x80,
                own.wrapping_add(1),
                own.wrapping_sub(1),
            ];
            for byte in [0, 1, 2, 3, 0x7F, 0x80, 0xFE, 0xFF].into_iter().chain(near) {
                let mut message = message.clone();
                message[at] = byte;
                every(&message[HEADER..], &mut seen);
            }
        }
    }
    assert!(seen.iter().all(|n| *n > 1_000), "{seen:?}");
}

#[test]
fn random_messages() {
    let mut random = Random(0x4175_7269_7321);
    let good = good();
    let mut seen = [0; 3];
    for round in 0..200_000 {
        let mut bytes = if round % 4 == 0 {
            (0..random.below(40)).map(|_| random.byte()).collect()
        } else {
            good[random.below(good.len())][HEADER..].to_vec()
        };
        random.damage(&mut bytes);
        every(&bytes, &mut seen);
    }
    assert!(seen.iter().all(|n| *n > 1_000), "{seen:?}");
}

/// Whole connections of a phone that sends nonsense.
#[test]
fn random_frames() {
    let mut random = Random(0x436F_6E6E_6563_7421);
    let good = good();
    let mut taken = 0;
    let mut answers = 0;
    let mut skipped = 0;
    for id in 0..20_000 {
        let mut joiner = Joiner::<512>::new();
        let mut phone = Connection::new(id, everything::VERSION, Role::None);
        let proved = id % 4 != 0;
        if proved {
            let hello = [0, 1, 1, 0, 1, 0, 2, 3, 0, 2];
            let _ = phone.receive::<everything::Command>(&hello, |_| Some(NonZeroU32::MIN));
            phone.verify_without_proof_in_a_test(Role::Owner);
        }
        let mut now = random.next();
        for _ in 0..20 {
            let mut message = good[random.below(good.len())].clone();
            if random.below(2) == 0 {
                random.damage(&mut message);
            }
            let length = (message.len() as u16).to_le_bytes();
            let mut rest = &message[..];
            let mut index = 0;
            while !rest.is_empty() || index == 0 {
                let (part, next) = rest.split_at(rest.len().min(17));
                let mut frame = match index {
                    0 => vec![0x80, length[0], length[1]],
                    _ => vec![index],
                };
                frame.extend(part);
                rest = next;
                index += 1;
                if random.below(20) == 0 {
                    random.damage(&mut frame);
                }
                now = now.wrapping_add(random.next() % 200);
                let message = match joiner.put(&frame, now) {
                    Ok(Some(message)) => message,
                    Ok(None) => {
                        skipped += 1;
                        continue;
                    }
                    Err(refusal) => {
                        assert_eq!(refusal.answer().len(), 9);
                        answers += 1;
                        continue;
                    }
                };
                let received = phone.receive::<everything::Command>(message, |s| {
                    (s == 9).then_some(NonZeroU32::MIN)
                });
                let ticket = match received {
                    Received::Answer(answer) => {
                        assert!([9, 11].contains(&answer.len()));
                        answers += 1;
                        continue;
                    }
                    Received::Auris(ticket, request) => {
                        use auris::Request::{Hello, Prove};
                        assert!(!matches!(request, Hello(_) | Prove(_)));
                        ticket
                    }
                    Received::Product(ticket, _) => ticket,
                    Received::Prove(ticket, _) => {
                        assert!(!proved, "a second proof");
                        assert!(phone.refuse(ticket, 5, 0).is_some());
                        answers += 1;
                        continue;
                    }
                };
                assert!(proved, "a phone without a proof got through");
                taken += 1;
                if random.below(3) != 0 {
                    assert!(phone.refuse(ticket, 14, 0).is_some());
                }
            }
        }
    }
    assert!(taken > 1_000 && answers > 1_000 && skipped > 1_000);
}

/// The sizes that the schema tool works out are the ones that are written.
#[test]
fn the_largest_size_is_right() {
    let good = good();
    let longest = |group, kind| {
        let same = good.iter().filter(|m| m[..2] == [group, kind]);
        same.map(Vec::len).max().unwrap()
    };
    fn most<M: Message>(longest: impl Fn(u8, u8) -> usize) {
        assert_eq!(longest(M::GROUP, M::KIND), M::MOST);
    }
    most::<auris::Device>(longest);
    most::<auris::Prove>(longest);
    most::<auris::Welcome>(longest);
    most::<everything::Numbers>(longest);
    most::<everything::Texts>(longest);
    most::<everything::Lists>(longest);
    most::<everything::Grown>(longest);
    most::<Changed<everything::Place>>(longest);
    most::<Reading<everything::Motor>>(longest);
}
