//! What `auris::settings!` makes. The values themselves are tested in `auris-storage`.

mod settings {
    use auris::settings::Text;

    auris::settings! {
        /// In percent.
        brightness: u8 = 40,
        // The names of the arguments in the commands that the macro makes.
        out: bool = false,
        name: Text<16> = Text::new("Lamp"),
    }
}
use settings::SETTINGS;

#[test]
fn each_has_its_type_and_its_default() {
    let brightness: u8 = SETTINGS.brightness.default();
    let out: bool = SETTINGS.out.default();
    assert_eq!((brightness, out), (40, false));
    assert_eq!(SETTINGS.name.default().as_str(), "Lamp");
}

#[cfg(feature = "shell")]
#[test]
fn the_commands_stand_beside_the_built_in_ones() {
    use auris::shell::{self, Commands};
    const _: &Commands = shell::commands![
        settings::settings,
        settings::get,
        settings::set,
        settings::unset
    ];
}
