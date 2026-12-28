// Made by auris-schema from the schema every_thing 2.3. Change that file, not this one.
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
fn numbers_as_bytes() {
    good(Numbers { on: true, a: 18, b: 4660, c: 305419896, d: 5, e: 4660, f: -7, side: Side::Right, }, "400107010112341278563412053412F9FFFFFF01");
    other(Numbers { on: true, a: 18, b: 4660, c: 305419896, d: 5, e: 4660, f: -7, side: Side::Right, }, "400107010112341278563412053412F9FFFFFF01FF");
    cut::<Numbers>("400107010112341278563412053412F9FFFFFF01", &[]);
    malformed::<Numbers>("400107010212341278563412053412F9FFFFFF01");
    limit::<Numbers>("400107010104341278563412053412F9FFFFFF01");
    limit::<Numbers>("4001070101122B0178563412053412F9FFFFFF01");
    limit::<Numbers>("400107010112419C78563412053412F9FFFFFF01");
    limit::<Numbers>("400107010112341201286BEE053412F9FFFFFF01");
    limit::<Numbers>("400107010112341278563412FA3412F9FFFFFF01");
    limit::<Numbers>("400107010112341278563412063412F9FFFFFF01");
    limit::<Numbers>("40010701011234127856341205D3FEF9FFFFFF01");
    limit::<Numbers>("400107010112341278563412053412FAFFFFFF01");
    limit::<Numbers>("400107010112341278563412053412F9FFFFFFFF");
    good(Numbers { on: false, a: 5, b: 300, c: 0, d: -5, e: -300, f: -2147483648, side: Side::Left, }, "4001070100052C0100000000FBD4FE0000008000");
    good(Numbers { on: true, a: 255, b: 40000, c: 4000000000, d: 5, e: 32767, f: -7, side: Side::Right, }, "4001070101FF409C00286BEE05FF7FF9FFFFFF01");
}

#[test]
fn numbers_reply_as_bytes() {
    good(NumbersReply { sum: 305419896, note: "\u{feff}", }, "408107017856341203EFBBBF");
    other(NumbersReply { sum: 305419896, note: "\u{feff}", }, "408107017856341203EFBBBFFF");
    cut::<NumbersReply>("408107017856341203EFBBBF", &[]);
    malformed::<NumbersReply>("408107017856341201FF");
    limit::<NumbersReply>("408107017856341206616161616161");
    good(NumbersReply { sum: -2147483648, note: "", }, "408107010000008000");
    good(NumbersReply { sum: 2147483647, note: "üüa", }, "40810701FFFFFF7F05C3BCC3BC61");
}

#[test]
fn texts_as_bytes() {
    good(Texts { title: "\u{feff}$'\"\\", data: &[1, 2, 3, 4, 5], }, "4002070107EFBBBF2427225C05000102030405");
    other(Texts { title: "\u{feff}$'\"\\", data: &[1, 2, 3, 4, 5], }, "4002070107EFBBBF2427225C05000102030405FF");
    cut::<Texts>("4002070107EFBBBF2427225C05000102030405", &[]);
    malformed::<Texts>("4002070101FF05000102030405");
    limit::<Texts>("4002070129616161616161616161616161616161616161616161616161616161616161616161616161616161616105000102030405");
    limit::<Texts>("4002070107EFBBBF2427225C41000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000");
    good(Texts { title: "", data: &[], }, "40020701000000");
    good(Texts { title: "üüüüüüüüüüüüüüüüüüüü", data: &[171; 64], }, "4002070128C3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BC4000ABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABAB");
}

#[test]
fn texts_reply_as_bytes() {
    good(TextsReply, "40820701");
    other(TextsReply, "40820701FF");
    cut::<TextsReply>("40820701", &[]);
}

#[test]
fn lists_as_bytes() {
    good(Lists { flags: [false, true, true], colours: [Colour::Green, Colour::DarkBlue], levels: [-100, 100, 100], one: [0], }, "407E070100010101FF9CFF6400640000000000");
    other(Lists { flags: [false, true, true], colours: [Colour::Green, Colour::DarkBlue], levels: [-100, 100, 100], one: [0], }, "407E070100010101FF9CFF6400640000000000FF");
    cut::<Lists>("407E070100010101FF9CFF6400640000000000", &[]);
    malformed::<Lists>("407E070101010201FF9CFF6400640000000000");
    limit::<Lists>("407E0701000101FFFE9CFF6400640000000000");
    limit::<Lists>("407E070100010101FF640064009BFF00000000");
    limit::<Lists>("407E070100010101FF64006400650000000000");
    good(Lists { flags: [false, false, false], colours: [Colour::Green, Colour::Green], levels: [-100, -100, -100], one: [0], }, "407E070100000001019CFF9CFF9CFF00000000");
    good(Lists { flags: [true, true, true], colours: [Colour::DarkBlue, Colour::DarkBlue], levels: [100, 100, 100], one: [4294967295], }, "407E0701010101FFFF640064006400FFFFFFFF");
}

#[test]
fn lists_reply_as_bytes() {
    good(ListsReply, "40FE0701");
    other(ListsReply, "40FE0701FF");
    cut::<ListsReply>("40FE0701", &[]);
}

#[test]
fn grown_as_bytes() {
    good(Grown { first: 18, second: 4660, third: Colour::DarkBlue, fourth: "\u{feff}$'\"\\", fifth: &[1, 2, 3, 4], sixth: [-128, 18], seventh: true, }, "40030701123412FF07EFBBBF2427225C040001020304801201");
    other(Grown { first: 18, second: 4660, third: Colour::DarkBlue, fourth: "\u{feff}$'\"\\", fifth: &[1, 2, 3, 4], sixth: [-128, 18], seventh: true, }, "40030701123412FF07EFBBBF2427225C040001020304801201FF");
    other(Grown { first: 18, second: 500, third: Colour::DarkBlue, fourth: "it's $5", fifth: &[], sixth: [-1, -1], seventh: true, }, "4003070112");
    other(Grown { first: 18, second: 4660, third: Colour::DarkBlue, fourth: "it's $5", fifth: &[], sixth: [-1, -1], seventh: true, }, "40030701123412FF");
    other(Grown { first: 18, second: 4660, third: Colour::DarkBlue, fourth: "\u{feff}$'\"\\", fifth: &[], sixth: [-1, -1], seventh: true, }, "40030701123412FF07EFBBBF2427225C");
    cut::<Grown>("40030701123412FF07EFBBBF2427225C040001020304801201", &[5, 8, 16]);
    limit::<Grown>("40030701120000FF07EFBBBF2427225C040001020304801201");
    limit::<Grown>("40030701123412FE07EFBBBF2427225C040001020304801201");
    malformed::<Grown>("40030701123412FF01FF040001020304801201");
    limit::<Grown>("40030701123412FF15616161616161616161616161616161616161616161040001020304801201");
    limit::<Grown>("40030701123412FF07EFBBBF2427225C05000000000000801201");
    malformed::<Grown>("40030701123412FF07EFBBBF2427225C040001020304801202");
    good(Grown { first: 0, second: 1, third: Colour::Green, fourth: "", fifth: &[], sixth: [-128, -128], seventh: false, }, "4003070100010001000000808000");
    good(Grown { first: 255, second: 65535, third: Colour::DarkBlue, fourth: "üüüüüüüüüü", fifth: &[171; 4], sixth: [127, 127], seventh: true, }, "40030701FFFFFFFF14C3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BC0400ABABABAB7F7F01");
}

#[test]
fn grown_reply_as_bytes() {
    good(GrownReply, "40830701");
    other(GrownReply, "40830701FF");
    cut::<GrownReply>("40830701", &[]);
}

#[test]
fn only_new_as_bytes() {
    good(OnlyNew { level: 18, }, "4004070112");
    other(OnlyNew { level: 18, }, "4004070112FF");
    other(OnlyNew { level: 7, }, "40040701");
    cut::<OnlyNew>("4004070112", &[4]);
    good(OnlyNew { level: 0, }, "4004070100");
    good(OnlyNew { level: 255, }, "40040701FF");
}

#[test]
fn only_new_reply_as_bytes() {
    good(OnlyNewReply, "40840701");
    other(OnlyNewReply, "40840701FF");
    cut::<OnlyNewReply>("40840701", &[]);
}

#[test]
fn nothing_as_bytes() {
    good(Nothing, "40050701");
    other(Nothing, "40050701FF");
    cut::<Nothing>("40050701", &[]);
}

#[test]
fn nothing_reply_as_bytes() {
    good(NothingReply, "40850701");
    other(NothingReply, "40850701FF");
    cut::<NothingReply>("40850701", &[]);
}

#[test]
fn place_as_bytes() {
    good(Changed { revision: 2147483690, record: Place { at: [-2147483648, 305419896], label: "\u{feff}$'\"", moving: true, } }, "418107012A000080000000807856341206EFBBBF24272201");
    other(Changed { revision: 2147483690, record: Place { at: [-2147483648, 305419896], label: "\u{feff}$'\"", moving: true, } }, "418107012A000080000000807856341206EFBBBF24272201FF");
    other(Changed { revision: 2147483690, record: Place { at: [-2147483648, 305419896], label: "\u{feff}$'\"", moving: false, } }, "418107012A000080000000807856341206EFBBBF242722");
    cut::<Changed<Place>>("418107012A000080000000807856341206EFBBBF24272201", &[23]);
    malformed::<Changed<Place>>("418107012A000080000000807856341201FF01");
    limit::<Changed<Place>>("418107012A00008000000080785634120D6161616161616161616161616101");
    malformed::<Changed<Place>>("418107012A000080000000807856341206EFBBBF24272202");
    good(Changed { revision: 2147483690, record: Place { at: [-2147483648, -2147483648], label: "", moving: false, } }, "418107012A00008000000080000000800000");
    good(Changed { revision: 2147483690, record: Place { at: [2147483647, 2147483647], label: "üüüüüü", moving: true, } }, "418107012A000080FFFFFF7FFFFFFF7F0CC3BCC3BCC3BCC3BCC3BCC3BC01");
}

#[test]
fn empty_as_bytes() {
    good(Changed { revision: 2147483690, record: Empty }, "41FE07012A000080");
    other(Changed { revision: 2147483690, record: Empty }, "41FE07012A000080FF");
    cut::<Changed<Empty>>("41FE07012A000080", &[]);
}

#[test]
fn motor_as_bytes() {
    good(Reading { count: 65534, at_ms: 4026591840, values: Motor { current: 305419896, } }, "42870701FEFF60EA00F078563412");
    other(Reading { count: 65534, at_ms: 4026591840, values: Motor { current: 305419896, } }, "42870701FEFF60EA00F078563412FF");
    cut::<Reading<Motor>>("42870701FEFF60EA00F078563412", &[]);
    good(Reading { count: 65534, at_ms: 4026591840, values: Motor { current: -2147483648, } }, "42870701FEFF60EA00F000000080");
    good(Reading { count: 65534, at_ms: 4026591840, values: Motor { current: 2147483647, } }, "42870701FEFF60EA00F0FFFFFF7F");
}

#[test]
fn debug_as_bytes() {
    good(Reading { count: 65534, at_ms: 4026591840, values: Debug { utf8: "\u{feff}$'", wrong: Wrong::Same, } }, "42880701FEFF60EA00F005EFBBBF242701");
    other(Reading { count: 65534, at_ms: 4026591840, values: Debug { utf8: "\u{feff}$'", wrong: Wrong::Same, } }, "42880701FEFF60EA00F005EFBBBF242701FF");
    cut::<Reading<Debug>>("42880701FEFF60EA00F005EFBBBF242701", &[]);
    malformed::<Reading<Debug>>("42880701FEFF60EA00F001FF01");
    limit::<Reading<Debug>>("42880701FEFF60EA00F00A6161616161616161616101");
    limit::<Reading<Debug>>("42880701FEFF60EA00F005EFBBBF2427FF");
    good(Reading { count: 65534, at_ms: 4026591840, values: Debug { utf8: "", wrong: Wrong::Other, } }, "42880701FEFF60EA00F00000");
    good(Reading { count: 65534, at_ms: 4026591840, values: Debug { utf8: "üüüüa", wrong: Wrong::Same, } }, "42880701FEFF60EA00F009C3BCC3BCC3BCC3BC6101");
}
