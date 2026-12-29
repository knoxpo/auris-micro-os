//! The rules without power cuts: the button, tries, waits, two phones, roles, damage and full flash,
//! in each profile of the ESP32 with a place for pairing keys.

mod common;

use auris_boot::Flash;
use auris_chip_esp32::layout;
use auris_pairing::*;
use auris_storage::{Error, Kind, Storage};
use common::*;

/// Wrong codes in a row, with the button before each and after the wait.
fn wrong(d: &mut Device, tries: u8) {
    for _ in 0..tries {
        d.now += LONGEST_WAIT_MS;
        d.pairing.button(d.now);
        d.start(1, 1).unwrap();
        d.fail(1);
    }
}

#[test]
fn without_the_button_or_after_60_seconds_it_is_closed() {
    for mut d in devices() {
        assert_eq!(d.start(1, 1).unwrap_err(), Refusal::Closed);
        d.pairing.button(d.now);
        d.now += OPEN_MS - 1;
        assert_eq!(d.check(), Ok(()));
        d.now += 1;
        assert!(!d.pairing.is_open(d.now));
        assert_eq!(d.check(), Err(Refusal::Closed));
        assert_eq!(d.start(1, 1).unwrap_err(), Refusal::Closed);
        assert_eq!(d.count(), None);
        // A restart closes it too.
        d.pairing.button(d.now);
        d.restart();
        assert_eq!(d.check(), Err(Refusal::Closed));
    }
}

#[test]
fn nobody_gets_a_role_without_a_proof() {
    for mut d in devices() {
        d.pairing.button(d.now);
        for left in [2, 1, 0] {
            d.start(1, 1).unwrap();
            assert_eq!(d.count(), Some(3 - left));
            d.fail(1);
            assert_eq!(d.phones(), []);
        }
        // Three for each press.
        assert_eq!(d.start(1, 1).unwrap_err(), Refusal::Closed);
        d.pairing.button(d.now);
        assert_eq!(d.check(), Ok(()));
    }
}

#[test]
fn after_ten_wrong_codes_it_waits_longer_each_time() {
    for mut d in devices() {
        wrong(&mut d, 9);
        d.pairing.button(d.now);
        assert_eq!(d.check(), Ok(()));
        for minutes in [1, 2, 4, 5, 5] {
            wrong(&mut d, 1);
            let wait = minutes * 60_000;
            let blocked = |wait_ms: u64| {
                let wait_ms = wait_ms as u32;
                Err(Refusal::Blocked { wait_ms })
            };
            d.pairing.button(d.now);
            assert_eq!(d.check(), blocked(wait));
            // The button does not help, and nor does a restart: the whole wait starts again.
            d.now += wait / 2;
            d.pairing.button(d.now);
            assert_eq!(d.check(), blocked(wait - wait / 2));
            let count = d.count();
            assert_eq!(d.start(1, 1), blocked(wait - wait / 2));
            assert_eq!(d.count(), count);
            d.restart();
            d.pairing.button(d.now);
            assert_eq!(d.check(), blocked(wait));
            d.now += wait;
            d.pairing.button(d.now);
            assert_eq!(d.check(), Ok(()));
        }
        // A right code starts again from 0, also after a restart.
        assert_eq!(d.pair(1), Ok(Role::Owner));
        assert_eq!(d.count(), Some(0));
        wrong(&mut d, 9);
        d.restart();
        d.pairing.button(d.now);
        assert_eq!(d.check(), Ok(()));
    }
}

#[test]
fn the_count_stops_at_its_highest_number() {
    let mut d = Device::new(&layout::LITE_1M);
    wrong(&mut d, 255);
    assert_eq!(d.count(), Some(255));
    wrong(&mut d, 3);
    assert_eq!(d.count(), Some(255));
}

#[test]
fn only_one_phone_at_a_time_is_at_its_proof() {
    for mut d in devices() {
        d.pairing.button(d.now);
        d.start(1, 1).unwrap();
        d.now += 1_000;
        let busy = Refusal::Busy { wait_ms: 9_000 };
        assert_eq!(d.start(2, 2).unwrap_err(), busy);
        assert_eq!(d.count(), Some(1));
        // Another connection that ends changes nothing.
        d.pairing.gone(2);
        assert_eq!(d.check(), Err(busy));
        assert_eq!(d.finish(1, 1), Ok(Role::Owner));

        // One that breaks off is counted, and the next may start at once.
        d.pairing.button(d.now);
        d.start(3, 2).unwrap();
        d.pairing.gone(3);
        d.start(4, 3).unwrap();
        assert_eq!(d.count(), Some(2));
        // The right code comes from a connection that is gone. It does not end the other one's try.
        assert_eq!(d.finish(3, 2), Err(Refusal::NotProved));
        assert!(matches!(d.check(), Err(Refusal::Busy { .. })));
        assert_eq!(d.finish(4, 3), Ok(Role::User));
        assert_eq!(d.phones(), [(1, Role::Owner), (3, Role::User)]);
    }
}

#[test]
fn a_proof_that_takes_too_long_does_not_count_as_one() {
    for mut d in devices() {
        d.pairing.button(d.now);
        d.start(1, 1).unwrap();
        d.now += PROOF_MS;
        // The place is free again, whether the slow one still ends or not.
        d.start(2, 2).unwrap();
        assert_eq!(d.finish(1, 1), Err(Refusal::NotProved));
        d.now += PROOF_MS;
        assert_eq!(d.finish(2, 2), Err(Refusal::NotProved));
        assert_eq!((d.count(), d.phones().len()), (Some(2), 0));
        // One that began in the 60 seconds may end after them.
        d.pairing.button(d.now);
        d.now += OPEN_MS - 1;
        d.start(3, 1).unwrap();
        d.now += 5_000;
        assert_eq!(d.finish(3, 1), Ok(Role::Owner));
    }
}

#[test]
fn the_first_phone_is_the_owner_and_the_fifth_finds_no_place() {
    for mut d in devices() {
        assert_eq!(d.pair(1), Ok(Role::Owner));
        // A right code closes pairing.
        assert_eq!(d.check(), Err(Refusal::Closed));
        for n in 2..=4 {
            assert_eq!(d.pair(n), Ok(Role::User));
        }
        d.restart();
        let all = [
            (1, Role::Owner),
            (2, Role::User),
            (3, Role::User),
            (4, Role::User),
        ];
        assert_eq!(d.phones(), all);
        // Refused before it can use up a try.
        d.pairing.button(d.now);
        assert_eq!(d.check(), Err(Refusal::NotAllowed));
        assert_eq!(d.start(5, 5).unwrap_err(), Refusal::NotAllowed);
        assert_eq!(d.count(), Some(0));

        // The app of a user that was installed again takes the place that it had, also in a full list. That of the
        // owner does not, and hears why. It uses up no try.
        d.pairing.button(d.now);
        let refused = d.start_as(1, Some(id(1)), 6);
        assert_eq!(refused, Err(Refusal::OwnersPlace));
        assert_eq!(d.count(), Some(0));
        d.start_as(1, Some(id(3)), 7).unwrap();
        assert_eq!(d.finish(1, 7), Ok(Role::User));
        d.restart();
        let all = [
            (1, Role::Owner),
            (2, Role::User),
            (7, Role::User),
            (4, Role::User),
        ];
        assert_eq!(d.phones(), all);

        // Only the owner may remove the others, and he stays.
        for other in [2, 7] {
            let refused = d.forget_others(&id(other));
            assert_eq!(refused, Err(Refusal::NotAllowed));
        }
        d.pairing.button(d.now);
        d.start_as(1, Some(id(4)), 8).unwrap();
        assert_eq!(d.forget_others(&id(1)), Ok(()));
        assert_eq!(d.finish(1, 8), Err(Refusal::NotProved));
        d.restart();
        assert_eq!(d.phones(), [(1, Role::Owner)]);
        // One that says it is known, but is not any more, is a new one.
        d.pairing.button(d.now);
        d.start_as(1, Some(id(4)), 9).unwrap();
        assert_eq!(d.finish(1, 9), Ok(Role::User));
    }
}

#[test]
fn a_phone_comes_back_with_everything_and_shows_no_keys() {
    for mut d in devices() {
        d.pair(1).unwrap();
        d.restart();
        let [Some(phone), None, None, None] = phones(&d.storage, &mut d.flash).unwrap() else {
            panic!("another number of phones");
        };
        assert_eq!((phone.id, phone.key, phone.bond), (id(1), key(1), bond(1)));
        assert_eq!(format!("{phone:?}"), "Phone(Owner)");
    }
}

#[test]
fn reading_the_phones_leaves_nothing_of_what_was_there() {
    for mut d in devices() {
        let mut places = [const { None }; PHONES];
        d.pair(1).unwrap();
        d.pair(2).unwrap();
        read_phones(&d.storage, &mut d.flash, &mut places).unwrap();
        assert_eq!(places, phones(&d.storage, &mut d.flash).unwrap());
        assert_eq!(places.iter().flatten().count(), 2);
        d.forget_others(&id(1)).unwrap();
        read_phones(&d.storage, &mut d.flash, &mut places).unwrap();
        assert!(matches!(&places, [Some(p), None, None, None] if p.id == id(1)));
    }
}

#[test]
fn a_reset_clears_the_phones_and_the_name_and_keeps_the_count() {
    for mut d in devices() {
        d.pair(1).unwrap();
        d.pair(2).unwrap();
        d.set_name("kitchen").unwrap();
        d.storage.set(&mut d.flash, &PRODUCT, &[7]).unwrap();
        wrong(&mut d, 10);
        d.pairing.button(d.now);
        d.reset().unwrap();
        assert_eq!(d.check(), Err(Refusal::Closed));
        for _ in 0..2 {
            assert_eq!((d.phones(), d.name()), (vec![], None));
            assert_eq!(d.product(), None);
            assert_eq!(d.count(), Some(10));
            d.pairing.button(d.now);
            let wait_ms = 60_000;
            assert_eq!(d.check(), Err(Refusal::Blocked { wait_ms }));
            d.restart();
        }
        d.now += LONGEST_WAIT_MS;
        assert_eq!(d.pair(3), Ok(Role::Owner));
    }
}

#[test]
fn a_reset_that_failed_lets_nobody_in_and_goes_on_at_the_next_start() {
    for mut d in devices() {
        d.pair(1).unwrap();
        let failed = d
            .pairing
            .reset(&mut d.storage, &mut d.flash, |_, _| Err(Error::Full));
        assert_eq!(failed, Err(Error::Full));
        d.pairing.button(d.now);
        assert_eq!(d.check(), Err(Refusal::Failed));
        // A name would take the place of the mark.
        assert_eq!(d.set_name("hall"), Err(Refusal::Failed));
        d.restart();
        assert_eq!(d.pair(2), Ok(Role::Owner));
    }
}

/// One write or erase of the reset reports an error, and then somebody sets a name.
#[test]
fn a_reset_with_a_flash_error_is_not_forgotten_for_a_name() {
    for mut d in devices() {
        d.pair(1).unwrap();
        d.pair(2).unwrap();
        d.storage.set(&mut d.flash, &PRODUCT, &[7]).unwrap();
        let mut refused = 0;
        for at in 0.. {
            let mut d = d.with(d.flash.clone());
            d.flash.fail_once = Some(at);
            if d.reset().is_ok() {
                break;
            }
            d.flash.fail_once = None;
            refused += u32::from(d.set_name("hall").is_err());
            d.restart();
            assert_eq!((d.phones(), d.product()), (vec![], None), "{at}");
        }
        assert!(refused > 5, "{refused}");
    }
}

/// Turns each bit of the settings, long after a reset.
#[test]
fn damage_does_not_bring_a_finished_reset_back() {
    for mut d in devices() {
        d.pair(1).unwrap();
        d.set_name("kitchen").unwrap();
        d.reset().unwrap();
        d.restart();
        d.storage.set(&mut d.flash, &PRODUCT, &[7]).unwrap();
        d.pair(2).unwrap();
        d.pair(3).unwrap();
        let phones = d.phones();
        let used: Vec<_> = d
            .settings()
            .filter(|&at| d.flash.data[at] != 0xFF)
            .collect();
        for at in used {
            for bit in 0..8 {
                let mut flash = d.flash.clone();
                flash.data[at] ^= 1 << bit;
                assert_eq!(d.with(flash).phones(), phones, "{at:#x} {bit}");
            }
        }
    }
}

/// Flash of which one read fails.
struct BadRead<'a> {
    flash: &'a mut sim::Sim,
    left: usize,
}

impl Flash for BadRead<'_> {
    type Error = sim::PowerCut;
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), sim::PowerCut> {
        self.left = self.left.wrapping_sub(1);
        if self.left == usize::MAX {
            return Err(sim::PowerCut);
        }
        self.flash.read(offset, buf)
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), sim::PowerCut> {
        self.flash.program(offset, data)
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), sim::PowerCut> {
        self.flash.erase_sector(offset)
    }
}

#[test]
fn a_read_that_fails_at_the_start_does_not_save_the_wait() {
    for mut d in devices() {
        d.pair(1).unwrap();
        wrong(&mut d, 14);
        let id = DeviceId::from_random(*app::DEVICE).unwrap();
        let mut opened = 0;
        for left in 0.. {
            let mut flash = BadRead {
                flash: &mut d.flash,
                left,
            };
            let pairing = Pairing::open(&mut d.storage, &mut flash, id, d.now, |_, _| Ok(()));
            let unused = flash.left < usize::MAX / 2;
            // Or the start says that flash does not work.
            if let Ok(pairing) = pairing {
                d.pairing = pairing;
                d.pairing.button(d.now);
                let wait_ms = LONGEST_WAIT_MS as u32;
                assert_eq!(d.check(), Err(Refusal::Blocked { wait_ms }), "{left}");
                opened += 1;
            }
            if unused {
                break;
            }
        }
        assert!(opened > 1);
    }
}

/// The settings and the pairing keys hold as much as a program can store.
#[test]
fn full_flash_stops_nothing() {
    for length in [1, 256] {
        for mut d in devices() {
            let counts = d.fill(length);
            for round in 0..20 {
                wrong(&mut d, 9);
                assert_eq!(d.count(), Some(9));
                for n in 1..=4 {
                    d.pair(n).unwrap();
                }
                d.set_name(&"n".repeat(NAME_MAX)).unwrap();
                // The other part of the system has its room beside this one.
                let epoch = [round; 8];
                d.storage.set(&mut d.flash, &EPOCH, &epoch).unwrap();
                d.restart();
                assert_eq!(d.phones().len(), 4);
                d.forget_others(&id(1)).unwrap();
                assert_eq!(d.phones(), [(1, Role::Owner)]);
                // Only what belongs to pairing, but the pairing keys of the program go too.
                let (storage, flash) = (&mut d.storage, &mut d.flash);
                d.pairing.reset(storage, flash, |_, _| Ok(())).unwrap();
                assert_eq!(d.phones(), []);
                assert_eq!(d.fill(length), counts);
            }
            assert_eq!(d.filled(length), counts);
        }
    }
}

/// Turns each bit of the settings. A lower count may never come out.
#[test]
fn damaged_settings_never_give_tries_back() {
    for profile in [&layout::LITE_512K, &layout::MICRO] {
        let mut d = Device::new(profile);
        d.set_name("kitchen").unwrap();
        wrong(&mut d, 11);
        let settings = d.settings();
        let used: Vec<_> = settings.filter(|&at| d.flash.data[at] != 0xFF).collect();
        let (mut blocked, mut failed) = (0, 0);
        for at in used {
            for bit in 0..8 {
                let mut flash = d.flash.clone();
                flash.data[at] ^= 1 << bit;
                let mut d = d.with(flash);
                // The first start, and one after a change that rewrites everything.
                for _ in 0..2 {
                    d.restart();
                    d.pairing.button(d.now);
                    match d.check() {
                        Err(Refusal::Blocked { wait_ms: 120_000 }) => blocked += 1,
                        Err(Refusal::Failed) => failed += 1,
                        other => panic!("{at:#x} {bit}: {other:?}"),
                    }
                    let nobody = 99;
                    let rewritten = d.storage.clear_owner(&mut d.flash, Kind::Setting, nobody);
                    rewritten.unwrap();
                }
            }
        }
        assert!(blocked > 100 && failed > 100, "{blocked} {failed}");
    }
}

/// Everything that makes the settings valid is gone, so the store starts from nothing.
#[test]
fn destroyed_settings_are_not_empty_settings() {
    for mut d in devices() {
        d.pair(1).unwrap();
        wrong(&mut d, 1);
        for bank in d.settings().step_by(0x1000) {
            d.flash.data[bank..][..48].fill(0);
        }
        for _ in 0..3 {
            d.restart();
            d.pairing.button(d.now);
            assert_eq!(d.start(1, 1).unwrap_err(), Refusal::Failed);
            assert_eq!(d.count(), None);
            // Phones that the device knows are not touched.
            assert_eq!(d.phones(), [(1, Role::Owner)]);
        }
        // A factory reset is no way out here. It takes the phones, and then nobody can pair.
        assert_eq!(d.reset(), Ok(()));
        for _ in 0..2 {
            d.restart();
            assert_eq!(d.phones(), []);
            assert_eq!(d.pair(1), Err(Refusal::Failed));
        }
    }
}

/// Turns bits of the pairing keys. Nobody becomes the owner of a device that may have one.
#[test]
fn damaged_pairing_keys_make_nobody_the_owner() {
    let mut d = Device::new(&layout::LITE_1M);
    d.pair(1).unwrap();
    d.pair(2).unwrap();
    let area = d.pairing_keys();
    let used: Vec<_> = area.filter(|&at| d.flash.data[at] != 0xFF).collect();
    let (mut paired, mut failed) = (0, 0);
    for at in used {
        for bit in [0, 5] {
            let mut flash = d.flash.clone();
            flash.data[at] ^= 1 << bit;
            let mut d = d.with(flash);
            match d.pair(3) {
                Ok(role) => {
                    assert_eq!(role, Role::User, "{at:#x}");
                    paired += 1;
                }
                Err(Refusal::Failed) => {
                    failed += 1;
                    assert!(!d.phones().contains(&(1, Role::Owner)));
                    // The way out is at the device.
                    d.reset().unwrap();
                    d.restart();
                    assert_eq!(d.pair(3), Ok(Role::Owner));
                }
                other => panic!("{at:#x}: {other:?}"),
            }
        }
    }
    assert!(paired > 50 && failed > 50, "{paired} {failed}");
}

#[test]
fn flash_that_does_not_write_refuses_every_try() {
    for mut d in devices() {
        d.pairing.button(d.now);
        d.flash.fail_once = Some(0);
        d.flash.fail_more = usize::MAX;
        for _ in 0..5 {
            assert_eq!(d.start(1, 1).unwrap_err(), Refusal::Failed);
        }
        d.flash.fail_once = None;
        d.flash.fail_more = 0;
        d.start(1, 1).unwrap();
        // The phone cannot be stored, so it is no owner.
        d.flash.fail_once = Some(0);
        assert_eq!(d.finish(1, 1), Err(Refusal::Failed));
        assert_eq!(d.count(), Some(1));
        assert_eq!(d.pair(2), Ok(Role::Owner));
        d.restart();
        assert_eq!(d.phones(), [(2, Role::Owner)]);
    }
}

/// What a device holds that never had this package: an epoch, and values of its program.
#[test]
fn a_device_of_before_can_pair() {
    for profile in &PROFILES {
        let (mut flash, layout) = empty(profile);
        let mut storage = Storage::open(&mut flash, &layout).unwrap();
        storage.set(&mut flash, &EPOCH, &[3; 8]).unwrap();
        storage.set(&mut flash, &PRODUCT, &[7]).unwrap();
        let mut d = Device::new(profile).with(flash);
        assert_eq!(d.pair(1), Ok(Role::Owner));
        d.restart();
        assert_eq!(d.product(), Some(7));
        let mut epoch = [0; 8];
        let epoch = d.storage.get(&mut d.flash, &EPOCH, &mut epoch).unwrap();
        assert_eq!(epoch, Some(&[3; 8][..]));
    }
}

#[test]
fn nano_has_no_place_for_phones() {
    let (flash, layout) = empty(&layout::NANO);
    let mut before = flash.clone();
    Storage::open(&mut before, &layout).unwrap();
    let Err((error, flash)) = Device::on(flash, layout) else {
        panic!("Nano has no radio");
    };
    assert_eq!(error, Error::NoPairing);
    assert!(flash.data == before.data);
}

#[test]
fn names_have_a_limit() {
    let mut d = Device::new(&layout::MICRO);
    assert_eq!(d.name(), None);
    let long = "n".repeat(NAME_MAX + 1);
    assert_eq!(d.set_name(&long), Err(Refusal::Failed));
    d.set_name("Küche").unwrap();
    d.restart();
    assert_eq!(d.name().as_deref(), Some("Küche"));
}
