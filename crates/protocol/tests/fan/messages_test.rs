// Made by auris-schema from the schema fan 1.0. Change that file, not this one.
//
// Each message as bytes that auris-schema made without this code, cut at every length, and with
// values that are not allowed.
//
// What a message could be named like has its full path here.

use auris_protocol::{Changed, Message, Reader, Reading, write};

use super::messages::*;

const NUMBER: u16 = 263;

fn bytes(hex: &str) -> &'static [u8] {
    let byte = |at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
    (0..hex.len()).step_by(2).map(byte).collect::<std::vec::Vec<_>>().leak()
}

fn read<M: auris_protocol::Decode<'static>>(
    bytes: &'static [u8],
) -> Result<M, auris_protocol::Wrong> {
    Reader::new(&bytes[auris_protocol::HEADER..]).value()
}

/// The message has exactly these bytes.
fn good<M>(message: M, hex: &str)
where
    M: Message + auris_protocol::Decode<'static> + std::cmp::PartialEq + std::fmt::Debug,
{
    let mut out = [0; 2048];
    assert_eq!(write(NUMBER, &message, &mut out), Some(bytes(hex)), "{message:?}");
    assert!(bytes(hex).len() <= M::MOST);
    other(message, hex);
}

/// These bytes are from another version, and mean this message.
fn other<M>(message: M, hex: &str)
where
    M: auris_protocol::Decode<'static> + std::cmp::PartialEq + std::fmt::Debug,
{
    assert_eq!(read(bytes(hex)), Ok(message), "{hex}");
}

/// Every shorter length is wrong, except these.
fn cut<M: auris_protocol::Decode<'static>>(hex: &str, ends: &[usize]) {
    for end in auris_protocol::HEADER..bytes(hex).len() {
        let wrong = read::<M>(&bytes(hex)[..end]).err();
        assert_eq!(wrong.is_none(), ends.contains(&end), "{hex} up to {end}");
        let short = matches!(wrong, None | Some(auris_protocol::Wrong::Malformed));
        assert!(short, "{hex} up to {end}");
    }
}

fn limit<M: auris_protocol::Decode<'static>>(hex: &str) {
    assert_eq!(read::<M>(bytes(hex)).err(), Some(auris_protocol::Wrong::OutOfRange), "{hex}");
}

fn malformed<M: auris_protocol::Decode<'static>>(hex: &str) {
    assert_eq!(read::<M>(bytes(hex)).err(), Some(auris_protocol::Wrong::Malformed), "{hex}");
}

#[test]
fn set_speed_as_bytes() {
    good(SetSpeed { level: 18, }, "4001070112");
    other(SetSpeed { level: 18, }, "4001070112FF");
    cut::<SetSpeed>("4001070112", &[]);
    limit::<SetSpeed>("4001070165");
    good(SetSpeed { level: 0, }, "4001070100");
    good(SetSpeed { level: 100, }, "4001070164");
}

#[test]
fn set_speed_reply_as_bytes() {
    good(SetSpeedReply, "40810701");
    other(SetSpeedReply, "40810701FF");
    cut::<SetSpeedReply>("40810701", &[]);
}

#[test]
fn faster_as_bytes() {
    good(Faster { steps: 10, }, "400207010A");
    other(Faster { steps: 10, }, "400207010AFF");
    cut::<Faster>("400207010A", &[]);
    limit::<Faster>("400207010B");
    good(Faster { steps: 0, }, "4002070100");
}

#[test]
fn faster_reply_as_bytes() {
    good(FasterReply, "40820701");
    other(FasterReply, "40820701FF");
    cut::<FasterReply>("40820701", &[]);
}

#[test]
fn rename_as_bytes() {
    good(Rename { title: "\u{feff}$'\"\\", }, "4003070107EFBBBF2427225C");
    other(Rename { title: "\u{feff}$'\"\\", }, "4003070107EFBBBF2427225CFF");
    cut::<Rename>("4003070107EFBBBF2427225C", &[]);
    malformed::<Rename>("4003070101FF");
    limit::<Rename>("40030701296161616161616161616161616161616161616161616161616161616161616161616161616161616161");
    good(Rename { title: "", }, "4003070100");
    good(Rename { title: "üüüüüüüüüüüüüüüüüüüü", }, "4003070128C3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BC");
}

#[test]
fn rename_reply_as_bytes() {
    good(RenameReply, "40830701");
    other(RenameReply, "40830701FF");
    cut::<RenameReply>("40830701", &[]);
}

#[test]
fn speed_as_bytes() {
    good(Changed { revision: 2147483690, record: Speed { level: 18, } }, "418107012A00008012");
    other(Changed { revision: 2147483690, record: Speed { level: 18, } }, "418107012A00008012FF");
    cut::<Changed<Speed>>("418107012A00008012", &[]);
    good(Changed { revision: 2147483690, record: Speed { level: 0, } }, "418107012A00008000");
    good(Changed { revision: 2147483690, record: Speed { level: 255, } }, "418107012A000080FF");
}

#[test]
fn title_as_bytes() {
    good(Changed { revision: 2147483690, record: Title { title: "\u{feff}$'\"\\", } }, "418207012A00008007EFBBBF2427225C");
    other(Changed { revision: 2147483690, record: Title { title: "\u{feff}$'\"\\", } }, "418207012A00008007EFBBBF2427225CFF");
    cut::<Changed<Title>>("418207012A00008007EFBBBF2427225C", &[]);
    malformed::<Changed<Title>>("418207012A00008001FF");
    limit::<Changed<Title>>("418207012A000080296161616161616161616161616161616161616161616161616161616161616161616161616161616161");
    good(Changed { revision: 2147483690, record: Title { title: "", } }, "418207012A00008000");
    good(Changed { revision: 2147483690, record: Title { title: "üüüüüüüüüüüüüüüüüüüü", } }, "418207012A00008028C3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BC");
}

#[test]
fn hours_as_bytes() {
    good(Changed { revision: 2147483690, record: Hours { hours: 305419896, } }, "418507012A00008078563412");
    other(Changed { revision: 2147483690, record: Hours { hours: 305419896, } }, "418507012A00008078563412FF");
    cut::<Changed<Hours>>("418507012A00008078563412", &[]);
    good(Changed { revision: 2147483690, record: Hours { hours: 0, } }, "418507012A00008000000000");
    good(Changed { revision: 2147483690, record: Hours { hours: 4294967295, } }, "418507012A000080FFFFFFFF");
}

#[test]
fn blocked_as_bytes() {
    good(Changed { revision: 2147483690, record: Blocked }, "418607012A000080");
    other(Changed { revision: 2147483690, record: Blocked }, "418607012A000080FF");
    cut::<Changed<Blocked>>("418607012A000080", &[]);
}

#[test]
fn air_as_bytes() {
    good(Changed { revision: 2147483690, record: Air { inside: 4660, outside: 4660, } }, "418707012A00008034123412");
    other(Changed { revision: 2147483690, record: Air { inside: 4660, outside: 4660, } }, "418707012A00008034123412FF");
    cut::<Changed<Air>>("418707012A00008034123412", &[]);
    good(Changed { revision: 2147483690, record: Air { inside: -32768, outside: -32768, } }, "418707012A00008000800080");
    good(Changed { revision: 2147483690, record: Air { inside: 32767, outside: 32767, } }, "418707012A000080FF7FFF7F");
}

#[test]
fn current_as_bytes() {
    good(Reading { count: 65534, at_ms: 4026591840, values: Current { current: 4660, } }, "42810701FEFF60EA00F03412");
    other(Reading { count: 65534, at_ms: 4026591840, values: Current { current: 4660, } }, "42810701FEFF60EA00F03412FF");
    cut::<Reading<Current>>("42810701FEFF60EA00F03412", &[]);
    good(Reading { count: 65534, at_ms: 4026591840, values: Current { current: 0, } }, "42810701FEFF60EA00F00000");
    good(Reading { count: 65534, at_ms: 4026591840, values: Current { current: 65535, } }, "42810701FEFF60EA00F0FFFF");
}

#[test]
fn noise_as_bytes() {
    good(Reading { count: 65534, at_ms: 4026591840, values: Noise { levels: [0, 18, 18, 18], } }, "42820701FEFF60EA00F000121212");
    other(Reading { count: 65534, at_ms: 4026591840, values: Noise { levels: [0, 18, 18, 18], } }, "42820701FEFF60EA00F000121212FF");
    cut::<Reading<Noise>>("42820701FEFF60EA00F000121212", &[]);
    good(Reading { count: 65534, at_ms: 4026591840, values: Noise { levels: [0, 0, 0, 0], } }, "42820701FEFF60EA00F000000000");
    good(Reading { count: 65534, at_ms: 4026591840, values: Noise { levels: [255, 255, 255, 255], } }, "42820701FEFF60EA00F0FFFFFFFF");
}
