// Made by auris-schema from the schema auris 1.0. Change that file, not this one.
//
// Each message as bytes that auris-schema made without this code, cut at every length, and with
// values that are not allowed.
//
// What a message could be named like has its full path here.

use auris_protocol::{Message, Reader, write};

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
fn hello_as_bytes() {
    good(Hello { protocol: [0, 18], schema: [0, 18], largest: 4660, }, "00010701001200123412");
    other(Hello { protocol: [0, 18], schema: [0, 18], largest: 4660, }, "00010701001200123412FF");
    cut::<Hello>("00010701001200123412", &[]);
    limit::<Hello>("00010701001200127F00");
    good(Hello { protocol: [0, 0], schema: [0, 0], largest: 128, }, "00010701000000008000");
    good(Hello { protocol: [255, 255], schema: [255, 255], largest: 65535, }, "00010701FFFFFFFFFFFF");
}

#[test]
fn welcome_as_bytes() {
    good(Welcome { protocol: [0, 18], schema: [0, 18], largest: 4660, remembered: Role::Owner, }, "0081070100120012341202");
    other(Welcome { protocol: [0, 18], schema: [0, 18], largest: 4660, remembered: Role::Owner, }, "0081070100120012341202FF");
    cut::<Welcome>("0081070100120012341202", &[]);
    limit::<Welcome>("00810701001200123412FF");
    good(Welcome { protocol: [0, 0], schema: [0, 0], largest: 0, remembered: Role::None, }, "0081070100000000000000");
    good(Welcome { protocol: [255, 255], schema: [255, 255], largest: 65535, remembered: Role::Owner, }, "00810701FFFFFFFFFFFF02");
}

#[test]
fn refused_as_bytes() {
    good(Refused { reason: 18, wait: 305419896, }, "00FF07011278563412");
    other(Refused { reason: 18, wait: 305419896, }, "00FF07011278563412FF");
    cut::<Refused>("00FF07011278563412", &[]);
    good(Refused { reason: 0, wait: 0, }, "00FF07010000000000");
    good(Refused { reason: 255, wait: 4294967295, }, "00FF0701FFFFFFFFFF");
}

#[test]
fn prove_as_bytes() {
    good(Prove { proof: &[1, 2, 3, 4, 5], }, "0101070105000102030405");
    other(Prove { proof: &[1, 2, 3, 4, 5], }, "0101070105000102030405FF");
    cut::<Prove>("0101070105000102030405", &[]);
    limit::<Prove>("0101070101010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000");
    good(Prove { proof: &[], }, "010107010000");
    good(Prove { proof: &[171; 256], }, "010107010001ABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABAB");
}

#[test]
fn continue_as_bytes() {
    good(Continue { proof: &[1, 2, 3, 4, 5], }, "0181070105000102030405");
    other(Continue { proof: &[1, 2, 3, 4, 5], }, "0181070105000102030405FF");
    cut::<Continue>("0181070105000102030405", &[]);
    limit::<Continue>("0181070101010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000");
    good(Continue { proof: &[], }, "018107010000");
    good(Continue { proof: &[171; 256], }, "018107010001ABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABABAB");
}

#[test]
fn proved_as_bytes() {
    good(Proved { role: Role::Owner, }, "0182070102");
    other(Proved { role: Role::Owner, }, "0182070102FF");
    cut::<Proved>("0182070102", &[]);
    limit::<Proved>("01820701FF");
    good(Proved { role: Role::None, }, "0182070100");
}

#[test]
fn get_device_as_bytes() {
    good(GetDevice, "01020701");
    other(GetDevice, "01020701FF");
    cut::<GetDevice>("01020701", &[]);
}

#[test]
fn device_as_bytes() {
    good(Device { id: [0, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18], product: "\u{feff}$'\"\\", name: "\u{feff}$'\"\\", firmware: [0, 4660, 4660], }, "018307010012121212121212121212121212121207EFBBBF2427225C07EFBBBF2427225C000034123412");
    other(Device { id: [0, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18, 18], product: "\u{feff}$'\"\\", name: "\u{feff}$'\"\\", firmware: [0, 4660, 4660], }, "018307010012121212121212121212121212121207EFBBBF2427225C07EFBBBF2427225C000034123412FF");
    cut::<Device>("018307010012121212121212121212121212121207EFBBBF2427225C07EFBBBF2427225C000034123412", &[]);
    malformed::<Device>("018307010012121212121212121212121212121201FF07EFBBBF2427225C000034123412");
    limit::<Device>("01830701001212121212121212121212121212122161616161616161616161616161616161616161616161616161616161616161616107EFBBBF2427225C000034123412");
    malformed::<Device>("018307010012121212121212121212121212121207EFBBBF2427225C01FF000034123412");
    limit::<Device>("018307010012121212121212121212121212121207EFBBBF2427225C21616161616161616161616161616161616161616161616161616161616161616161000034123412");
    good(Device { id: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], product: "", name: "", firmware: [0, 0, 0], }, "01830701000000000000000000000000000000000000000000000000");
    good(Device { id: [255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255], product: "üüüüüüüüüüüüüüüü", name: "üüüüüüüüüüüüüüüü", firmware: [65535, 65535, 65535], }, "01830701FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF20C3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BC20C3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCFFFFFFFFFFFF");
}

#[test]
fn set_name_as_bytes() {
    good(SetName { name: "\u{feff}$'\"\\", }, "0103070107EFBBBF2427225C");
    other(SetName { name: "\u{feff}$'\"\\", }, "0103070107EFBBBF2427225CFF");
    cut::<SetName>("0103070107EFBBBF2427225C", &[]);
    malformed::<SetName>("0103070101FF");
    limit::<SetName>("0103070121616161616161616161616161616161616161616161616161616161616161616161");
    good(SetName { name: "", }, "0103070100");
    good(SetName { name: "üüüüüüüüüüüüüüüü", }, "0103070120C3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BCC3BC");
}

#[test]
fn forget_others_as_bytes() {
    good(ForgetOthers, "01040701");
    other(ForgetOthers, "01040701FF");
    cut::<ForgetOthers>("01040701", &[]);
}

#[test]
fn done_as_bytes() {
    good(Done, "01840701");
    other(Done, "01840701FF");
    cut::<Done>("01840701", &[]);
}

#[test]
fn sync_as_bytes() {
    good(Sync { start: 305419896, revision: 305419896, }, "020107017856341278563412");
    other(Sync { start: 305419896, revision: 305419896, }, "020107017856341278563412FF");
    cut::<Sync>("020107017856341278563412", &[]);
    good(Sync { start: 0, revision: 0, }, "020107010000000000000000");
    good(Sync { start: 4294967295, revision: 4294967295, }, "02010701FFFFFFFFFFFFFFFF");
}

#[test]
fn synced_as_bytes() {
    good(Synced { start: 305419896, revision: 305419896, }, "028107017856341278563412");
    other(Synced { start: 305419896, revision: 305419896, }, "028107017856341278563412FF");
    cut::<Synced>("028107017856341278563412", &[]);
    good(Synced { start: 0, revision: 0, }, "028107010000000000000000");
    good(Synced { start: 4294967295, revision: 4294967295, }, "02810701FFFFFFFFFFFFFFFF");
}

#[test]
fn take_as_bytes() {
    good(Take { scope: 18, time: 4660, }, "03010701123412");
    other(Take { scope: 18, time: 4660, }, "03010701123412FF");
    cut::<Take>("03010701123412", &[]);
    good(Take { scope: 0, time: 0, }, "03010701000000");
    good(Take { scope: 255, time: 65535, }, "03010701FFFFFF");
}

#[test]
fn release_as_bytes() {
    good(Release { scope: 18, }, "0302070112");
    other(Release { scope: 18, }, "0302070112FF");
    cut::<Release>("0302070112", &[]);
    good(Release { scope: 0, }, "0302070100");
    good(Release { scope: 255, }, "03020701FF");
}

#[test]
fn given_as_bytes() {
    good(Given { scope: 18, time: 4660, }, "03810701123412");
    other(Given { scope: 18, time: 4660, }, "03810701123412FF");
    cut::<Given>("03810701123412", &[]);
    good(Given { scope: 0, time: 0, }, "03810701000000");
    good(Given { scope: 255, time: 65535, }, "03810701FFFFFF");
}

#[test]
fn released_as_bytes() {
    good(Released { scope: 18, }, "0382070112");
    other(Released { scope: 18, }, "0382070112FF");
    cut::<Released>("0382070112", &[]);
    good(Released { scope: 0, }, "0382070100");
    good(Released { scope: 255, }, "03820701FF");
}

#[test]
fn ended_as_bytes() {
    good(Ended { scope: 18, }, "0383070112");
    other(Ended { scope: 18, }, "0383070112FF");
    cut::<Ended>("0383070112", &[]);
    good(Ended { scope: 0, }, "0383070100");
    good(Ended { scope: 255, }, "03830701FF");
}
