//! Which key opens the shell of a release.

use auris_shell::Access;

type Key = (u32, &'static [u8; 65]);

const ONE: Key = (2, &[1; 65]);
const TWO: Key = (3, &[2; 65]);
/// That of the updates.
const UPDATE: Key = (1, &[9; 65]);
const UPDATES: &[(u32, [u8; 65])] = &[(1, *UPDATE.1)];
const NONE: &[Key] = &[];

#[test]
fn a_key_opens_the_shell_unless_it_signs_updates() {
    const ACCESS: Access = Access::new("lamp", &[ONE, TWO, (4, UPDATE.1)]);
    assert_eq!(ACCESS.product(), "lamp");
    for (id, key) in [(2, Some(ONE.1)), (3, Some(TWO.1)), (1, None), (4, None)] {
        assert_eq!(ACCESS.key(id, UPDATES), key, "{id}");
    }
    assert_eq!(ACCESS.key(4, &[]), Some(UPDATE.1));
    assert!(ACCESS.has_keys() && !ACCESS.has_only(UPDATES) && !ACCESS.has_only(&[]));
}

/// Nobody could use such a shell, so the device says it at its start.
#[test]
fn keys_that_are_all_for_updates_open_nothing() {
    const ACCESS: Access = Access::new("lamp", &[UPDATE, (4, UPDATE.1)]);
    assert!(ACCESS.has_only(&[(2, *ONE.1), UPDATES[0]]));
    assert!(!ACCESS.has_only(&[(2, *ONE.1)]));
    // An empty list is refused before the release is there.
    assert!(!Access::new("lamp", NONE).has_only(UPDATES));
}

#[test]
fn a_wrong_name_or_a_double_id_is_refused() {
    const LONGEST: &str = "greenhouse-light-and-heater-cont";
    assert_eq!(LONGEST.len(), 32);
    Access::new(LONGEST, NONE);
    let refused =
        |product, keys| std::panic::catch_unwind(|| _ = Access::new(product, keys)).is_err();
    for name in ["", "greenhouse-light-and-heater-contr", "läm", "a\nb"] {
        assert!(refused(name, NONE), "{name:?}");
    }
    assert!(!refused("lamp", &[ONE, TWO]));
    assert!(refused("lamp", &[ONE, TWO, (2, &[3; 65])]));
}
