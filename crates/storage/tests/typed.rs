//! Settings with names and types.

mod sim;

use auris_storage::{
    Error, Key, Kind, MAX_VALUE, Owner, Storage,
    typed::{AnySetting, OWNER, Setting, Text, check},
};
use sim::*;

const BRIGHTNESS: Setting<u8> = Setting::new("brightness", 40);
const OFFSET: Setting<i16> = Setting::new("offset", -5);
const NIGHT: Setting<bool> = Setting::new("night", false);
const NAME: Setting<Text<8>> = Setting::new("name", Text::new("Lamp"));

fn open(f: &mut Sim) -> Storage {
    Storage::open(f, &SMALL).unwrap()
}

#[test]
fn a_value_stays_and_the_default_comes_back() {
    let mut f = Sim::small();
    let mut s = open(&mut f);
    assert_eq!(BRIGHTNESS.get(&s, &mut f), Ok(40));
    BRIGHTNESS.set(&mut s, &mut f, 255).unwrap();
    OFFSET.set(&mut s, &mut f, i16::MIN).unwrap();
    NIGHT.set(&mut s, &mut f, true).unwrap();
    NAME.set(&mut s, &mut f, Text::new("Lämpli")).unwrap();
    let mut s = open(&mut f);
    assert_eq!(BRIGHTNESS.get(&s, &mut f), Ok(255));
    assert_eq!(OFFSET.get(&s, &mut f), Ok(i16::MIN));
    assert_eq!(NIGHT.get(&s, &mut f), Ok(true));
    assert_eq!(NAME.get(&s, &mut f).unwrap().as_str(), "Lämpli");
    BRIGHTNESS.unset(&mut s, &mut f).unwrap();
    assert_eq!(BRIGHTNESS.get(&open(&mut f), &mut f), Ok(40));
}

/// Another version of the program may have given the same name another type.
#[test]
fn a_value_of_another_type_does_not_count() {
    let mut f = Sim::small();
    let mut s = open(&mut f);
    OFFSET.set(&mut s, &mut f, 7).unwrap();
    assert_eq!(Setting::new("offset", 1u16).get(&s, &mut f), Ok(1));
    let long = Setting::new("name", Text::<20>::new(""));
    long.set(&mut s, &mut f, Text::new("longer than 8"))
        .unwrap();
    assert_eq!(NAME.get(&s, &mut f).unwrap().as_str(), "Lamp");
    // Nothing was lost for the version that knows it.
    assert_eq!(OFFSET.get(&s, &mut f), Ok(7));
}

#[test]
fn damage_is_an_error_and_not_the_default() {
    let mut f = Sim::small();
    let mut s = open(&mut f);
    NAME.set(&mut s, &mut f, Text::new("Unique")).unwrap();
    let at = f.data.windows(6).position(|w| w == b"Unique").unwrap();
    f.data[at] ^= 1;
    assert_eq!(NAME.get(&s, &mut f), Err(Error::Damaged));
    NAME.set(&mut s, &mut f, Text::new("Again")).unwrap();
    assert_eq!(NAME.get(&s, &mut f).unwrap().as_str(), "Again");
}

/// Without the version, no setting can be read. Changing one has to help, and must not touch other owners.
#[test]
fn a_damaged_version_is_repaired_by_the_next_change() {
    let other = Key::setting(Owner::new(7, 1), 1, 4);
    for unset in [false, true] {
        let mut f = Sim::small();
        let mut s = open(&mut f);
        s.set(&mut f, &other, b"stay").unwrap();
        let before = f.data.clone();
        NIGHT.set(&mut s, &mut f, true).unwrap();
        // Looks for a byte whose change damages the version.
        let changed: Vec<usize> = (0..f.data.len())
            .filter(|&at| f.data[at] != before[at])
            .collect();
        let found = changed.into_iter().any(|at| {
            f.data[at] ^= 2;
            let hit = s.version(&mut f, Kind::Setting, OWNER.id) == Err(Error::Damaged);
            if !hit {
                f.data[at] ^= 2;
            }
            hit
        });
        assert!(found);
        let mut s = open(&mut f);
        assert_eq!(NIGHT.get(&s, &mut f), Err(Error::Damaged));
        if unset {
            BRIGHTNESS.unset(&mut s, &mut f).unwrap();
            assert_eq!(BRIGHTNESS.get(&s, &mut f), Ok(40));
        } else {
            BRIGHTNESS.set(&mut s, &mut f, 60).unwrap();
            assert_eq!(BRIGHTNESS.get(&s, &mut f), Ok(60));
        }
        assert_eq!(NIGHT.get(&s, &mut f), Ok(false));
        assert_eq!(s.get(&mut f, &other, &mut [0; 4]), Ok(Some(&b"stay"[..])));
    }
}

#[test]
fn only_the_right_type_and_length_can_be_typed() {
    let to = &mut [0; MAX_VALUE];
    let cases: [(&dyn AnySetting, &[&str], &[&str]); 4] = [
        (
            &BRIGHTNESS,
            &["0", "255"],
            &["", "256", "-1", "+1", "1.5", "0x10", "true", " 1", "1 "],
        ),
        (
            &OFFSET,
            &["-32768", "32767"],
            &["-32769", "32768", "--1", "-", "+5"],
        ),
        (&NIGHT, &["true", "false"], &["yes", "1", "TRUE", ""]),
        (&NAME, &["", "12345678", "äöüß"], &["123456789", "äöüßx"]),
    ];
    for (setting, good, wrong) in cases {
        for text in good {
            let length = setting.parse(text, to).unwrap();
            let mut shown = String::new();
            setting.show(Some(&to[..length]), &mut shown).unwrap();
            assert_eq!(shown.trim_matches('"'), *text);
        }
        for text in wrong {
            assert_eq!(setting.parse(text, to), None, "{}: {text}", setting.name());
        }
    }
}

#[test]
fn it_shows_the_default_and_what_it_can_be() {
    let (mut shown, mut kind) = (String::new(), String::new());
    NAME.show(None, &mut shown).unwrap();
    NAME.show_kind(&mut kind).unwrap();
    assert_eq!(
        (shown.as_str(), kind.as_str()),
        ("\"Lamp\" (default)", "a text of up to 8 bytes")
    );
}

/// Devices keep these, so they can never change.
#[test]
fn the_place_and_the_bytes_in_flash_stay_the_same() {
    let mut f = Sim::small();
    let mut s = open(&mut f);
    OFFSET.set(&mut s, &mut f, 0x1234).unwrap();
    let mut bytes = [0; MAX_VALUE];
    let stored = s.get(&mut f, OFFSET.key(), &mut bytes).unwrap();
    assert_eq!(stored, Some(&[5, 0x34, 0x12][..]));
    assert_eq!(s.version(&mut f, Kind::Setting, OWNER.id), Ok(Some(1)));
    assert_eq!(OWNER.id, 0xFEFF);
    let same = Key::setting(OWNER, NUMBER_OF_OFFSET, 3);
    assert_eq!(*OFFSET.key(), same);
}
/// The FNV-1a hash of "offset", modulo 0xFFFF.
const NUMBER_OF_OFFSET: u16 = {
    let (name, mut hash, mut at) = (b"offset", 2_166_136_261u32, 0);
    while at < name.len() {
        hash = (hash ^ name[at] as u32).wrapping_mul(16_777_619);
        at += 1;
    }
    (hash % 65_535) as u16
};

#[test]
#[should_panic(expected = "two settings have the same name")]
fn two_with_one_name_are_refused() {
    check(&["a", "b", "a"]);
}
