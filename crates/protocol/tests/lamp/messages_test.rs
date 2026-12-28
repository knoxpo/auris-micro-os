// Made by auris-schema from the schema lamp 1.1. Change that file, not this one.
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

#[test]
fn set_light_as_bytes() {
    good(SetLight { level: 18, fade_ms: 4660, }, "40010701123412");
    other(SetLight { level: 18, fade_ms: 4660, }, "40010701123412FF");
    other(SetLight { level: 18, fade_ms: 0, }, "4001070112");
    cut::<SetLight>("40010701123412", &[5]);
    limit::<SetLight>("40010701653412");
    good(SetLight { level: 0, fade_ms: 0, }, "40010701000000");
    good(SetLight { level: 100, fade_ms: 65535, }, "4001070164FFFF");
}

#[test]
fn set_light_reply_as_bytes() {
    good(SetLightReply, "40810701");
    other(SetLightReply, "40810701FF");
    cut::<SetLightReply>("40810701", &[]);
}

#[test]
fn light_as_bytes() {
    good(Changed { revision: 2147483690, record: Light { mode: Mode::Blink, level: 18, } }, "418107012A0000800212");
    other(Changed { revision: 2147483690, record: Light { mode: Mode::Blink, level: 18, } }, "418107012A0000800212FF");
    cut::<Changed<Light>>("418107012A0000800212", &[]);
    limit::<Changed<Light>>("418107012A000080FF12");
    good(Changed { revision: 2147483690, record: Light { mode: Mode::Off, level: 0, } }, "418107012A0000800000");
    good(Changed { revision: 2147483690, record: Light { mode: Mode::Blink, level: 255, } }, "418107012A00008002FF");
}

#[test]
fn supply_as_bytes() {
    good(Reading { count: 65534, at_ms: 4026591840, values: Supply { voltage: 4660, temperature: 4660, } }, "42810701FEFF60EA00F034123412");
    other(Reading { count: 65534, at_ms: 4026591840, values: Supply { voltage: 4660, temperature: 4660, } }, "42810701FEFF60EA00F034123412FF");
    cut::<Reading<Supply>>("42810701FEFF60EA00F034123412", &[]);
    good(Reading { count: 65534, at_ms: 4026591840, values: Supply { voltage: 0, temperature: -32768, } }, "42810701FEFF60EA00F000000080");
    good(Reading { count: 65534, at_ms: 4026591840, values: Supply { voltage: 65535, temperature: 32767, } }, "42810701FEFF60EA00F0FFFFFF7F");
}
