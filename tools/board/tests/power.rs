//! The power service in `auris.toml`: each setting that passes, each that does not, and the code that
//! the board module gets for it.

use auris_board::{Power, Project, Refused, SETTINGS, TARGETS, lines, read_with};

const APP: &str =
    "schema = 1\n[app]\nprofile = \"micro\"\nboard = \"board.toml\"\n[services.power]\n";
const BATTERY: &str = "source = \"battery\"\nmonitor = \"cell\"\nlow_mv = 3500\nenough_mv = 3700\n";
const MAINS: &str = "source = \"mains\"\n";
const BOARD: &str = "schema = 1\n[board]\nname = \"x\"\ntarget = \"esp32-wroom-32\"\n";
const LED: &str = "[devices.led]\ndriver = \"auris-gpio-led\"\nbind = { output = 23 }\n";
const CELL: &str = "[devices.cell]\ndriver = \"auris-adc-voltage\"\nbind = { input = 34 }\nupper_ohms = 100000\nlower_ohms = 100000\n";
const POINTS: &str = "schema = 1\n[low]\nreported_mv = 3012\nmeasured_mv = 3050\n[high]\nreported_mv = 4118\nmeasured_mv = 4180\n";

fn read(service: &str, devices: &str) -> Result<Project, Refused> {
    let open = |file: &str| match file {
        SETTINGS => Ok(format!("{APP}{service}")),
        "board.toml" => Ok(format!("{BOARD}{devices}")),
        "points.toml" => Ok(POINTS.to_owned()),
        _ => Err("no such file".to_owned()),
    };
    read_with(open, TARGETS)
}

fn accepted(service: &str, devices: &str) -> Project {
    read(service, devices).unwrap_or_else(|r| panic!("{service}: {}", lines(&r.problems)))
}

#[test]
fn battery_and_mains_are_accepted() {
    let cell = Power::Battery {
        monitor: "cell".into(),
        low_mv: 3500,
        enough_mv: 3700,
    };
    assert_eq!(accepted(BATTERY, CELL).board.power, Some(cell));
    assert_eq!(accepted(MAINS, "").board.power, Some(Power::Mains));
    // Then the device is an ordinary one.
    let project = accepted(MAINS, CELL);
    let module = project.module();
    assert!(module.contains("pub cell: ::auris::wiring::VoltageInput"));
}

/// Without a calibration, the voltage can be further off than the two limits are apart.
#[test]
fn a_battery_without_a_calibration_gets_a_warning() {
    let warnings = |service, devices: &str| lines(&accepted(service, devices).warnings);
    let warning = warnings(BATTERY, CELL);
    let expected = "auris.toml:7: cell has no calibration in the board file, so its voltage can be about 10 % off";
    assert!(warning.starts_with(expected), "{warning}");
    assert!(!warning.contains('\n'), "{warning}");
    let calibrated = format!("{CELL}calibration = \"points.toml\"\n");
    assert_eq!(warnings(BATTERY, &calibrated), "");
    assert_eq!(warnings(MAINS, CELL), "");
}

/// The lowest and the highest limit that the resistors let through, and those beside them.
#[test]
fn limits_have_to_be_measurable() {
    let with = |low, enough| {
        BATTERY
            .replace("3500", &format!("{low}"))
            .replace("3700", &format!("{enough}"))
    };
    accepted(&with(300, 4400), CELL);
    let without = CELL.split("upper_ohms").next().unwrap();
    accepted(&with(150, 2200), without);
    for (low, enough, cell, message) in [
        (
            299,
            4400,
            CELL,
            "auris.toml:8: cell can measure only 300 to 4400 mV with its resistors, so low_mv = 299",
        ),
        (
            300,
            4401,
            CELL,
            "auris.toml:9: cell can measure only 300 to 4400 mV with its resistors, so enough_mv = 4401",
        ),
        (
            149,
            2200,
            without,
            "auris.toml:8: cell can measure only 150 to 2200 mV",
        ),
        (
            150,
            2201,
            without,
            "auris.toml:9: cell can measure only 150 to 2200 mV",
        ),
    ] {
        let error = lines(&read(&with(low, enough), cell).unwrap_err().problems);
        assert!(error.starts_with(message), "{message}\nis not in\n{error}");
    }
}

#[test]
fn wrong_settings_are_refused() {
    let battery = |from: &str, to: &str| {
        assert!(BATTERY.contains(from), "{from}");
        BATTERY.replace(from, to)
    };
    let named_power = LED.replace("led]", "power]");
    for (service, devices, message) in [
        (
            String::new(),
            CELL,
            ":5: source in [services.power] is missing",
        ),
        (
            battery("\"battery\"", "\"solar\""),
            CELL,
            ":6: there is no source solar. Use battery or mains",
        ),
        (
            battery("\"battery\"", "\"none\""),
            CELL,
            ":6: a device without the power service has no [services.power]. Remove the table",
        ),
        (
            "source = \"usb\"\n".into(),
            "",
            ":6: the source usb is planned and does not work yet",
        ),
        (
            "source = \"poe\"\n".into(),
            "",
            ":6: the source poe is planned",
        ),
        (
            "source = \"harvested\"\n".into(),
            "",
            ":6: the source harvested is planned",
        ),
        (
            "source = \"hybrid\"\n".into(),
            "",
            ":6: the source hybrid is planned",
        ),
        // Nothing would read these on mains.
        (
            battery("\"battery\"", "\"mains\""),
            CELL,
            ":7: unknown setting monitor in [services.power]. The settings there are: source",
        ),
        // A voltage does not say how full a battery is.
        (
            format!("{BATTERY}percent = true\n"),
            CELL,
            ":10: unknown setting percent in [services.power]. The settings there are: source, monitor, low_mv, enough_mv",
        ),
        (
            battery("monitor = \"cell\"\n", ""),
            CELL,
            ":5: monitor in [services.power] is missing",
        ),
        (
            battery("low_mv = 3500\n", ""),
            CELL,
            ":5: low_mv in [services.power] is missing",
        ),
        (
            battery("enough_mv = 3700\n", ""),
            CELL,
            ":5: enough_mv in [services.power] is missing",
        ),
        (
            battery("3500", "0"),
            CELL,
            ":8: low_mv in [services.power] has to be a number from 1 to 1000000",
        ),
        (
            battery("3700", "3500"),
            CELL,
            ":9: enough_mv has to be above low_mv, which is 3500",
        ),
        // The board.
        (
            BATTERY.into(),
            LED,
            ":7: monitor has to be the name of a device in the board file with the driver auris-adc-voltage. It has none yet",
        ),
        (
            battery("\"cell\"", "\"led\""),
            &format!("{LED}{CELL}"),
            ":7: monitor has to be the name of a device in the board file with the driver auris-adc-voltage. Use one of: cell",
        ),
        (
            MAINS.into(),
            &named_power,
            ":5: the board file has a device power, but the service needs this name",
        ),
    ] {
        let error = match read(&service, devices) {
            Ok(_) => panic!("accepted:\n{service}"),
            Err(refused) => lines(&refused.problems),
        };
        let message = format!("auris.toml{message}");
        assert!(error.starts_with(&message), "{message}\nis not in\n{error}");
        assert!(!error.contains('\n'), "{error}");
    }
    // Without the service, a device may have this name.
    let open = |file: &str| match file {
        SETTINGS => Ok(APP.replace("[services.power]\n", "")),
        _ => Ok(format!("{BOARD}{named_power}")),
    };
    let project = read_with(open, TARGETS).unwrap();
    assert_eq!(project.board.power, None);
    assert!(!project.module().contains("auris::power"));
}

/// A wrong monitor is not reported as missing.
#[test]
fn a_wrong_device_is_the_only_problem() {
    let error = lines(
        &read(BATTERY, &CELL.replace("34", "25"))
            .unwrap_err()
            .problems,
    );
    assert!(error.starts_with("board.toml:7: HW-005"), "{error}");
    assert!(!error.contains('\n'), "{error}");
}

/// The service takes the device over. That this compiles is tested by examples/esp32/power.
#[test]
fn the_module_has_the_service_in_place_of_the_device() {
    let module = accepted(BATTERY, &format!("{CELL}{LED}")).module();
    for part in [
        "pub struct Board {
    /// For auris-gpio-led, on GPIO23 (line 10).
    pub led: ::auris::wiring::Light,
    /// The power service, measured by cell on GPIO34 (line 5).
    pub power: ::auris::power::Battery,
}
",
        "            power: ::auris::power::Battery::new(
                // monitor
                ::auris::wiring::VoltageInput::new(
                    // input
                    const { ::auris::wiring::AnalogPin::new(::auris::wiring::__pin(34)) },
                    // upper_ohms
                    100000,
                    // lower_ohms
                    100000,
                    // calibration
                    ::core::option::Option::None,
                ),
                // low_mv
                3500,
                // enough_mv
                3700,
            ),
        })
",
        "pub fn enough_power() -> bool {
    ::auris::power::Battery::is_enough()
}
",
    ] {
        assert!(module.contains(part), "{part}\nis not in\n{module}");
    }
    let module = accepted(MAINS, LED).module();
    for part in [
        "    /// The power service.\n    pub power: ::auris::power::Mains,\n}\n",
        "            power: ::auris::power::Mains::new(),\n        })\n",
        "    ::auris::power::Mains::is_enough()\n",
    ] {
        assert!(module.contains(part), "{part}\nis not in\n{module}");
    }
}
