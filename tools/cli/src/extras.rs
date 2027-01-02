//! Code that a program holds only if something in the project asks for it: radio, ADC, update and
//! battery. `auris build` refuses it otherwise.

use auris_board::{Board, Power, is_driver};

use crate::{
    packages::{Package, SYSTEM},
    program,
};

pub struct Extra {
    pub name: &'static str,
    /// Words in the name of a package. Inside Auris, also in the name of a source file or module,
    /// so new code for one of these has to have such a name. Digits do not matter: `adc1` counts.
    words: &'static [&'static str],
    /// Packages whose names do not say it.
    known: &'static [&'static str],
    /// The features of the `auris` package that ask for it.
    features: &'static [&'static str],
}

pub const EXTRAS: [Extra; 4] = [
    Extra {
        name: "radio",
        words: &[
            "radio",
            "ble",
            "bluetooth",
            "wifi",
            "hci",
            "nimble",
            "bluedroid",
        ],
        known: &["trouble-host", "esp-phy"],
        features: &["bluetooth", "bluetooth-signal", "connect"],
    },
    Extra {
        name: "ADC",
        words: &["adc"],
        known: &[],
        features: &[],
    },
    Extra {
        name: "update",
        words: &["update", "updates", "updater", "ota"],
        known: &[],
        features: &["update"],
    },
    Extra {
        name: "battery",
        words: &["battery", "power", "charger"],
        known: &[],
        features: &[],
    },
];

/// Whether one of them is in the program, and why.
#[derive(Debug, PartialEq)]
pub struct Found {
    pub name: &'static str,
    /// Packages, and files of Auris such as `auris-chip-esp32/adc.rs`.
    pub found: Vec<String>,
    pub asked_by: Vec<String>,
}

impl Found {
    pub fn is_unwanted(&self) -> bool {
        !self.found.is_empty() && self.asked_by.is_empty()
    }
}

impl Extra {
    fn is_package(&self, name: &str) -> bool {
        self.known.contains(&name) || self.has_word(name)
    }

    fn has_word(&self, name: &str) -> bool {
        name.split(|c: char| !c.is_ascii_alphabetic())
            .any(|word| self.words.contains(&word))
    }

    /// `packages` were compiled for the chip. `sources` are the crate and file of all code in the
    /// program, and `names` all names in it.
    pub fn find<'a>(
        &self,
        root: &str,
        packages: &[Package],
        sources: impl Iterator<Item = (&'a str, &'a str)>,
        names: impl Iterator<Item = &'a str>,
        board: &Board,
    ) -> Found {
        let mut found = Vec::new();
        let mut asked_by = Vec::new();
        let ours = |p: &Package| p.auris && (is_driver(&p.name) || p.name == "auris-power");
        // Being compiled is enough, because code from C has no source file here. Every program
        // compiles our own drivers of devices and the power service, which have none, so those count
        // further down.
        for package in packages.iter().filter(|p| p.name != root && !ours(p)) {
            if self.is_package(&package.name) {
                found.push(package.name.clone());
                if package.used_by.iter().any(|(user, _)| user == root) {
                    asked_by.push(format!("{} in Cargo.toml", package.name));
                }
            }
        }
        let auris = |name: &str| packages.iter().find(|p| p.auris && p.has_crate(name));
        for (name, file) in sources {
            let wanted = |p: &&Package| self.has_word(file) || ours(p) && self.is_package(&p.name);
            if let Some(package) = auris(name).filter(wanted) {
                found.push(format!("{}/{file}", package.name));
            }
        }
        // Variables and constants have no source file, but the name of their module.
        for path in names.flat_map(program::paths) {
            let Some((name, rest)) = path.split_once("::") else {
                continue;
            };
            let modules = rest.rsplit_once("::").map_or("", |(modules, _)| modules);
            if let Some(package) = auris(name).filter(|_| self.has_word(modules)) {
                let file = modules.replace("::", "/");
                found.push(format!("{}/{file}.rs", package.name));
            }
        }
        found.sort();
        found.dedup();
        for feature in self.features {
            let asks = |(user, features): &(String, Vec<String>)| {
                user == root && features.iter().any(|f| f == feature)
            };
            let auris = packages.iter().filter(|p| p.auris && p.name == SYSTEM);
            if auris.flat_map(|p| &p.used_by).any(asks) {
                asked_by.push(format!("the feature {feature} of auris in Cargo.toml"));
            }
        }
        // There is no service for radio and updates in auris.toml yet, so only Cargo.toml can ask for them.
        if self.name == "ADC" {
            let devices = board.devices.iter().filter(|d| d.kind == "VoltageInput");
            asked_by.extend(devices.map(|d| format!("the device {}", d.name)));
            // Its sessions need random numbers, and without the radio those come from the ADC.
            let has = |p: &Package, feature| p.features.iter().any(|f| f == feature);
            let auris = |p: &&Package| p.auris && p.name == SYSTEM;
            if packages
                .iter()
                .find(auris)
                .is_some_and(|p| has(p, "shell-signed") && !has(p, "shell-off"))
            {
                asked_by.push("the shell of a release, for random numbers".into());
            }
        }
        // On mains, the same service has nothing to measure and needs none of it.
        if self.name == "battery" && matches!(board.power, Some(Power::Battery { .. })) {
            asked_by.push("the service power".into());
        }
        Found {
            name: self.name,
            found,
            asked_by,
        }
    }
}

#[cfg(test)]
mod tests {
    use auris_board::Device;

    use super::*;

    fn package(name: &str, auris: bool, used_by: &str) -> Package {
        Package {
            name: name.into(),
            crate_names: vec![name.replace('-', "_")],
            auris,
            used_by: vec![(used_by.into(), Vec::new())],
            ..Package::default()
        }
    }

    fn board(kinds: &[&'static str]) -> Board {
        let device = |kind: &&'static str| Device {
            name: "level".into(),
            line: None,
            driver: String::new(),
            kind,
            place: String::new(),
            pins: Vec::new(),
            fields: Vec::new(),
            outside: None,
            keeps_in_sleep: false,
        };
        Board {
            buses: Vec::new(),
            devices: kinds.iter().map(device).collect(),
            clock: None,
            power: None,
            sleep: None,
        }
    }

    /// The names of what is unwanted, with this as well in an ordinary program.
    fn unwanted(more: Option<Package>, file: (&str, &str), name: &str, board: &Board) -> String {
        let mut packages = vec![
            package("battery-lamp", false, ""),
            package("auris-chip-esp32", true, "auris"),
            package("other", false, "battery-lamp"),
        ];
        packages.extend(more);
        let files = [
            // The project itself and other packages may name their files as they like.
            ("battery_lamp", "power.rs"),
            ("other", "adc.rs"),
            ("auris_chip_esp32", "pin.rs"),
            ("core", "num/mod.rs"),
            file,
        ];
        let names = [
            "battery_lamp::battery::LEVEL",
            "auris_chip_esp32::pin::X",
            name,
        ];
        let found = EXTRAS.iter().map(|extra| {
            extra.find(
                "battery-lamp",
                &packages,
                files.into_iter(),
                names.into_iter(),
                board,
            )
        });
        let unwanted = found.filter(Found::is_unwanted);
        let list: Vec<_> = unwanted
            .map(|f| format!("{}: {}", f.name, f.found.join(", ")))
            .collect();
        list.join("; ")
    }

    const NO_FILE: (&str, &str) = ("core", "");

    #[test]
    fn a_program_with_buttons_only_has_none() {
        assert_eq!(unwanted(None, NO_FILE, "", &board(&["Button"])), "");
    }

    #[test]
    fn packages_that_nobody_asked_for_are_found() {
        for (name, expected) in [
            ("auris-radio-esp32", "radio: auris-radio-esp32"),
            ("trouble-host", "radio: trouble-host"),
            ("esp-wifi-sys-esp32", "radio: esp-wifi-sys-esp32"),
            ("bt-hci", "radio: bt-hci"),
            ("fast-adc", "ADC: fast-adc"),
            ("auris-update", "update: auris-update"),
            ("auris-power", "battery: auris-power"),
            ("adc1", "ADC: adc1"),
            ("esp32adc", "ADC: esp32adc"),
            ("wifi6", "radio: wifi6"),
            ("bluetooth5", "radio: bluetooth5"),
            ("bluedroid", "radio: bluedroid"),
            ("esp32-nimble", "radio: esp32-nimble"),
            ("ota2-client", "update: ota2-client"),
            ("updater", "update: updater"),
            ("charger", "battery: charger"),
            ("quota", ""),
            ("i2c-cable", ""),
        ] {
            let found = |used_by| {
                let more = Some(package(name, false, used_by));
                unwanted(more, NO_FILE, "", &board(&[]))
            };
            assert_eq!(found("other"), expected);
            // Naming it in Cargo.toml asks for it.
            assert_eq!(found("battery-lamp"), "");
        }
    }

    /// Unlike other packages, being compiled does not count.
    #[test]
    fn our_own_drivers_count_only_in_the_program() {
        let voltage = |auris| Some(package("auris-adc-voltage", auris, "auris"));
        let file = ("auris_adc_voltage", "lib.rs");
        let none = board(&["Button"]);
        assert_eq!(unwanted(voltage(true), NO_FILE, "", &none), "");
        let expected = "ADC: auris-adc-voltage/lib.rs";
        assert_eq!(unwanted(voltage(true), file, "", &none), expected);
        let analog = board(&["VoltageInput"]);
        assert_eq!(unwanted(voltage(true), file, "", &analog), "");
        // Somebody else's package with this name is not ours.
        let expected = "ADC: auris-adc-voltage";
        assert_eq!(unwanted(voltage(false), NO_FILE, "", &none), expected);
    }

    #[test]
    fn the_power_service_counts_only_in_the_program_and_asks_for_itself() {
        let service = || Some(package("auris-power", true, "auris"));
        let file = ("auris_power", "lib.rs");
        let mut board = board(&["Button"]);
        assert_eq!(unwanted(service(), NO_FILE, "", &board), "");
        let expected = "battery: auris-power/lib.rs";
        assert_eq!(unwanted(service(), file, "", &board), expected);
        let inside = ("auris_chip_esp32", "power.rs");
        let expected = "battery: auris-chip-esp32/power.rs";
        assert_eq!(unwanted(None, inside, "", &board), expected);
        // On mains, battery code is as unwanted as without the service.
        board.power = Some(Power::Mains);
        assert_eq!(unwanted(None, inside, "", &board), expected);
        let expected = "battery: auris-power/lib.rs";
        assert_eq!(unwanted(service(), file, "", &board), expected);
        let gauge = Some(package("battery-gauge", false, "other"));
        let expected = "battery: battery-gauge";
        assert_eq!(unwanted(gauge, NO_FILE, "", &board), expected);
        board.power = Some(Power::Battery {
            monitor: "level".into(),
            low_mv: 3500,
            enough_mv: 3700,
        });
        assert_eq!(unwanted(service(), file, "", &board), "");
        // It asks for nothing else.
        let adc = ("auris_chip_esp32", "adc.rs");
        let expected = "ADC: auris-chip-esp32/adc.rs";
        assert_eq!(unwanted(service(), adc, "", &board), expected);
    }

    #[test]
    fn code_inside_auris_is_found_by_its_file_or_module() {
        let none = board(&["Button"]);
        let file = ("auris_chip_esp32", "adc/registers.rs");
        let expected = "ADC: auris-chip-esp32/adc/registers.rs";
        assert_eq!(unwanted(None, file, "", &none), expected);
        let numbered = ("auris_chip_esp32", "adc1.rs");
        let expected = "ADC: auris-chip-esp32/adc1.rs";
        assert_eq!(unwanted(None, numbered, "", &none), expected);
        let name = "<auris_chip_esp32::adc::Curve as core::fmt::Debug>::fmt";
        let expected = "ADC: auris-chip-esp32/adc.rs";
        assert_eq!(unwanted(None, NO_FILE, name, &none), expected);
        let radio = ("auris_chip_esp32", "radio.rs");
        assert!(unwanted(None, radio, "", &none).starts_with("radio: "));
        // Only the project itself can ask with a feature of `auris`.
        for (name, package_name, file) in [
            ("update", "auris-ota", "update.rs"),
            ("radio", "auris-radio-esp32", "bluetooth.rs"),
        ] {
            let extra = EXTRAS.iter().find(|e| e.name == name).unwrap();
            let feature = extra.features[0];
            for (user, feature, wanted) in [
                ("battery-lamp", feature, true),
                ("battery-lamp", extra.features.last().unwrap(), true),
                ("battery-lamp", "print", false),
                ("other", feature, false),
            ] {
                let auris = Package {
                    used_by: vec![(user.into(), vec![feature.into()])],
                    ..package(SYSTEM, true, "")
                };
                let packages = [auris, package(package_name, true, "auris-start-esp32")];
                let files = [("auris_start_esp32", file)].into_iter();
                let found = extra.find("battery-lamp", &packages, files, [].into_iter(), &none);
                assert_eq!(found.is_unwanted(), !wanted, "{found:?}");
            }
        }
        // The shell of a release takes random numbers from it.
        for (features, expected) in [
            (&["shell"][..], "ADC: auris-kernel-esp32/adc.rs"),
            (&["shell", "shell-signed"], ""),
            (
                &["shell", "shell-signed", "shell-off"],
                "ADC: auris-kernel-esp32/adc.rs",
            ),
        ] {
            let auris = Package {
                features: features.iter().map(|f| (*f).into()).collect(),
                ..package(SYSTEM, true, "battery-lamp")
            };
            let packages = [auris, package("auris-kernel-esp32", true, "auris")];
            let extra = EXTRAS.iter().find(|e| e.name == "ADC").unwrap();
            let files = [("auris_kernel_esp32", "adc.rs")].into_iter();
            let found = extra.find("battery-lamp", &packages, files, [].into_iter(), &none);
            let unwanted = found.is_unwanted().then(|| found.found.join(", "));
            let expected = expected.strip_prefix("ADC: ").map(str::to_owned);
            assert_eq!(unwanted, expected);
        }
        // A device asks for the ADC, but not for the radio.
        let analog = board(&["VoltageInput"]);
        assert_eq!(unwanted(None, file, name, &analog), "");
        assert!(unwanted(None, radio, "", &analog).starts_with("radio: "));
    }
}
