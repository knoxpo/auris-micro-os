//! Every check of a board file has one example that passes and one that does not, in
//! tests/checks. Some have more, with a word after the code, such as HW-001-bus. The line at fault carries a comment such as `# refused: HW-001`.

use std::{collections::BTreeSet, fs, ops::RangeInclusive, path::Path};

use auris_board::{Project, RULES, Refused, SETTINGS, Sources, TARGETS, Wiring, lines, read_with};
use auris_chip_esp32::{adc, i2c::FREQUENCIES_HZ, one_wire, pin::Pin, pulse, pwm, spi, uart};

const APP: &str = "schema = 1\n[app]\nprofile = \"micro\"\nboard = \"board.toml\"\n";
const CALIBRATION: &str =
    include_str!("../../../examples/esp32/board-test/boards/calibration.toml");
const BOARD: &str = "schema = 1\n[board]\nname = \"x\"\ntarget = \"esp32-wroom-32\"\n";

fn read(app: &str, board: &str, targets: &[(&str, &str)]) -> Result<Project, Refused> {
    let open = |file: &str| match file {
        SETTINGS => Ok(app.to_owned()),
        "board.toml" => Ok(board.to_owned()),
        "boards/calibration.toml" => Ok(CALIBRATION.to_owned()),
        "falls.toml" => Ok(CALIBRATION.replace("measured_mv = 4100", "measured_mv = 1050")),
        "mixed.toml" => Ok(CALIBRATION.replace("reported_mv = 4000", "reported_mv = 1000")),
        "half.toml" => Ok(CALIBRATION.replace("[high]", "[higher]")),
        _ => Err("no such file".to_owned()),
    };
    read_with(open, targets)
}

fn example(name: &str) -> Option<String> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/checks");
    fs::read_to_string(folder.join(name)).ok()
}

#[test]
fn every_check_has_a_passing_and_a_failing_example() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/checks");
    let files = fs::read_dir(folder).unwrap().map(|file| {
        let name = file.unwrap().file_name().into_string().unwrap();
        let name = name.strip_suffix(".toml").unwrap();
        let pair = name
            .strip_suffix("-pass")
            .or(name.strip_suffix("-fail"))
            .unwrap();
        pair.to_owned()
    });
    let pairs: BTreeSet<_> = files.collect();
    for code in RULES.iter().map(|r| r.code) {
        assert!(pairs.contains(code), "{code} has no example");
    }
    for pair in &pairs {
        let code = RULES
            .iter()
            .map(|r| r.code)
            .find(|code| pair.starts_with(code))
            .expect(pair);
        let pass = example(&format!("{pair}-pass.toml")).expect(pair);
        let project =
            read(APP, &pass, TARGETS).unwrap_or_else(|r| panic!("{pair}: {}", lines(&r.problems)));
        assert_eq!(lines(&project.warnings), "", "{pair}");

        let fail = example(&format!("{pair}-fail.toml")).expect(pair);
        let (mark, found) = match read(APP, &fail, TARGETS) {
            Ok(project) => ("# warned: ", project.warnings),
            Err(refused) => ("# refused: ", refused.problems),
        };
        let [problem] = &found[..] else {
            panic!("{pair}: {}", lines(&found));
        };
        let mark = format!("{mark}{code}");
        let line = 1 + fail.lines().position(|l| l.ends_with(&mark)).expect(pair);
        assert_eq!((problem.code, problem.line), (Some(code), Some(line)));
        println!("{problem}");
    }
}

#[test]
fn every_check_has_a_long_version_and_a_line_in_the_documentation() {
    let documented = include_str!("../../../docs/board-files.md");
    let rows = documented.lines().filter(|l| l.starts_with("| HW-"));
    let rows: Vec<_> = rows.map(|l| &l[2..8]).collect();
    let codes: Vec<_> = RULES.iter().map(|r| r.code).collect();
    assert_eq!(rows, codes);
    // No code in the checks without a long version.
    let checks = concat!(
        include_str!("../src/check.rs"),
        include_str!("../src/lib.rs")
    );
    for (start, _) in checks.match_indices("\"HW-") {
        let code = &checks[start + 1..start + 7];
        assert!(codes.contains(&code), "{code}");
    }
    for rule in RULES {
        assert_eq!(
            rule.code.starts_with("HW-1"),
            rule.about.starts_with("Only warns: "),
            "{}",
            rule.code
        );
        for line in rule.details.lines().chain([rule.about]) {
            assert!(line.chars().count() <= 100, "{line}");
        }
    }
}

/// Without any package of a project.
fn read_board(
    file: &str,
    open: &dyn Fn(&str) -> Result<String, String>,
) -> Result<Wiring, Refused> {
    auris_board::read_board(file, &Sources::new(open, &|_| Ok(Vec::new())))
}

#[test]
fn a_board_file_is_checked_without_a_project() {
    let light = |pin| {
        format!("{BOARD}[devices.a]\ndriver = \"auris-gpio-led\"\nbind = {{ output = {pin} }}\n")
    };
    let read = |board: String| read_board("b.toml", &|_| Ok(board.clone()));
    let wiring = read(light(12)).unwrap();
    assert_eq!(wiring.target.id, "esp32-wroom-32");
    assert_eq!(wiring.board.devices[0].pin(), Some(12));
    assert_eq!(wiring.board.devices[0].binding(), "output");
    assert!(lines(&wiring.warnings).starts_with("b.toml:7: HW-101: "));
    let refused = read(light(34)).unwrap_err();
    assert!(lines(&refused.problems).starts_with("b.toml:7: HW-001: "));
    let refused = read_board("b.toml", &|_| Err("no such file".into())).unwrap_err();
    assert_eq!(
        lines(&refused.problems),
        "b.toml: cannot read this file: no such file"
    );
}

#[test]
fn wrong_board_files_are_refused() {
    const I2C: &str =
        "[buses.i2c0]\ntype = \"i2c\"\nbind = { sda = 21, scl = 22 }\nfrequency_hz = 100000\n";
    const SPI: &str = "[buses.spi2]\ntype = \"spi\"\nbind = { sck = 18, mosi = 23 }\n";
    let fast = format!("{}pull_up_ohms = ", I2C.replace("100000", "400000"));
    const LED: &str = "[devices.led]\ndriver = \"auris-gpio-led\"\n";
    const BUTTON: &str = "[devices.start]\ndriver = \"auris-gpio-button\"\n";
    const SENSOR: &str = "[devices.level]\ndriver = \"auris-vl53l0x\"\n";
    const VOLTAGE: &str = "[devices.v]\ndriver = \"auris-adc-voltage\"\nbind = { input = 34 }\n";
    // Each file starts with the four lines of BOARD.
    for (rest, message) in [
        // Buses.
        (
            "[devices.room]\ndriver = \"auris-ds18b20\"\nbind = { bus = \"x\" }",
            ":7: HW-007: bus of auris-ds18b20 has to be the name of a bus of the type one-wire. There is none yet, so add one, such as [buses.onewire0]",
        ),
        // Pins.
        (
            "LEDbind = { output = 24 }",
            ":7: HW-007: esp32-wroom-32 has no GPIO24, so use another pin, such as GPIO4",
        ),
        (
            "LEDbind = { output = 37 }",
            ":7: HW-007: esp32-wroom-32 has no GPIO37",
        ),
        (
            "LEDbind = { output = -1 }",
            ":7: HW-007: esp32-wroom-32 has no GPIO-1",
        ),
        (
            "LEDbind = { output = 256 }",
            ":7: HW-007: esp32-wroom-32 has no GPIO256",
        ),
        (
            "LEDbind = { output = 11 }",
            ":7: HW-002: GPIO11 belongs to the flash",
        ),
        (
            "LEDbind = { output = 1 }",
            ":7: HW-003: GPIO1 is taken by the serial console, so use",
        ),
        (
            "LEDbind = { output = 39 }",
            ":7: HW-001: output of led has to drive GPIO39, which is only an input",
        ),
        (
            "BUTTONbind = { input = 35 }\npull = \"up\"",
            ":8: HW-001: GPIO35 has no pull-up or pull-down",
        ),
        (
            "BUTTONbind = { input = 4 }\npull = \"left\"",
            ":8: pull has to be \"up\", \"down\" or \"none\"",
        ),
        (
            "I2CLEDbind = { output = 21 }",
            ":11: HW-003: GPIO21 is taken by sda of i2c0 in line 7",
        ),
        (
            "[buses.i2c0]\ntype = \"i2c\"\nbind = { sda = 21, scl = 21 }\nfrequency_hz = 10000",
            ":7: HW-003: GPIO21 is taken by sda of i2c0",
        ),
        (
            "[buses.i2c0]\ntype = \"i2c\"\nbind = { sda = 21, scl = 34 }\nfrequency_hz = 10000",
            ":7: HW-001: scl of i2c0 has to drive GPIO34",
        ),
        (
            "[devices.v]\ndriver = \"auris-adc-voltage\"\nbind = { input = 23 }",
            ":7: HW-007: GPIO23 is not connected to an ADC, so use another pin, such as GPIO32",
        ),
        // Bindings.
        (
            "LED",
            ":5: HW-007: devices.led has no bind table. Write `bind = { output = ... }`",
        ),
        (
            "LEDbind = { input = 4 }",
            ":7: HW-007: auris-gpio-led also needs the binding output",
        ),
        (
            "LEDbind = { output = 4, input = 5 }",
            ":7: HW-007: auris-gpio-led has no binding input",
        ),
        (
            "LEDbind = { output = \"i2c0\" }",
            ":7: HW-007: output of led has to be a GPIO number",
        ),
        (
            "SENSORbind = { bus = \"i2c0\" }",
            ":7: HW-007: bus of auris-vl53l0x has to be the name of a bus of the type i2c. There is none yet",
        ),
        (
            "I2CSENSORbind = { bus = 21 }",
            ":11: HW-007: bus of auris-vl53l0x has to be the name of a bus of the type i2c. Use one of: i2c0",
        ),
        // What the target has.
        (
            "[buses.i2c2]\ntype = \"i2c\"",
            ":6: HW-008: esp32-wroom-32 has no bus i2c2 of the type i2c. It has: i2c0 (type i2c), i2c1 (type i2c)",
        ),
        (
            "[buses.i2c0]\ntype = \"spi\"",
            ":6: HW-008: esp32-wroom-32 has no bus i2c0 of the type spi",
        ),
        (
            "[buses.i2c0]\ntype = \"i2c\"\nfrequency_hz = 400001",
            ":7: frequency_hz in [buses.i2c0] has to be a number from 10000 to 400000",
        ),
        // The format.
        (
            "LEDbind = { output = 4 }\nactive_hi = true",
            ":8: unknown setting active_hi in [devices.led]. The settings there are: driver, class, bind, active_low",
        ),
        (
            "LEDbind = { output = 4 }\nactive_low = 1",
            ":8: active_low in [devices.led] has to be true or false",
        ),
        (
            "LEDbind = { output = 4 }\npull = \"up\"",
            ":8: unknown setting pull",
        ),
        (
            "BUTTONbind = { input = 4 }\ndebounce_ms = 1001",
            ":8: debounce_ms in [devices.start] has to be a number from 0 to 1000",
        ),
        (
            "I2CSENSORbind = { bus = \"i2c0\" }",
            ":9: address in [devices.level] is missing. It has to be a number from 8 to 119",
        ),
        (
            "I2CSENSORbind = { bus = \"i2c0\" }\naddress = 0x78",
            ":12: address in [devices.level] has to be",
        ),
        (
            "I2CSENSORbind = { bus = \"i2c0\" }\naddress = 0x2a",
            ":12: HW-008: auris-vl53l0x works only with the address 0x29, but level has 0x2a",
        ),
        (
            "BUTTONbind = { input = 4 }\nlong_press_ms = 60001",
            ":8: long_press_ms in [devices.start] has to be a number from 0 to 60000",
        ),
        // A voltage.
        (
            "VOLTAGEupper_ohms = 100000",
            ":8: v needs both resistors that divide the voltage",
        ),
        ("VOLTAGElower_ohms = 100000", ":8: v needs both resistors"),
        (
            "VOLTAGEupper_ohms = 100000\nlower_ohms = 0",
            ":9: v needs both resistors",
        ),
        (
            "VOLTAGEupper_ohms = 10000001\nlower_ohms = 1",
            ":8: upper_ohms in [devices.v] has to be a number from 0 to 10000000",
        ),
        (
            "VOLTAGEcalibration = true",
            ":8: calibration in [devices.v] has to be text in quotes",
        ),
        (
            "VOLTAGEcalibration = \"nowhere.toml\"",
            "nowhere.toml: cannot read this file: no such file",
        ),
        (
            "VOLTAGEcalibration = \"falls.toml\"",
            "falls.toml:8: both voltages have to be higher in [high] than in [low]",
        ),
        (
            "VOLTAGEcalibration = \"mixed.toml\"",
            "mixed.toml:8: both voltages have to be higher",
        ),
        (
            "VOLTAGEcalibration = \"half.toml\"",
            "half.toml:8: unknown setting higher",
        ),
        (
            "I2Cpull_up_ohms = 999",
            ":9: HW-009: 999 ohm is so low that a device may not be able to pull the line down",
        ),
        (
            "I2Cpull_up_ohms = 23501",
            ":9: HW-009: 23501 ohm is so high that the line rises too slowly for i2c0 at 100000 Hz. Use 1000 to 23500 ohm",
        ),
        (
            "FAST7001",
            ":9: HW-009: 7001 ohm is so high that the line rises too slowly for i2c0 at 400000 Hz. Use 1000 to 7000 ohm",
        ),
        (
            "I2Cpull_up_ohms = true",
            ":9: pull_up_ohms in [buses.i2c0] has to be a number",
        ),
        (
            "[devices.led]\nbind = { output = 4 }",
            ":5: driver in [devices.led] is missing. It has to be text in quotes",
        ),
        (
            "[devices.Led]",
            ":5: \"Led\" cannot be the name of a device",
        ),
        (
            "[devices.loop]",
            ":5: loop cannot be the name of a device, because it is a word of Rust",
        ),
        ("I2C[devices.i2c0]", ":9: i2c0 is a bus already"),
        (
            "[device.led]",
            ":5: unknown setting device. The settings there are: schema, board, buses, devices",
        ),
        (
            "LED\n[devices.led]",
            ":8: this is not valid TOML: duplicate key",
        ),
        ("devices = 1", ":5: unknown setting devices in [board]"),
        // The buses and drivers of proposals/io-drivers.md.
        (
            "[buses.uart0]\ntype = \"uart\"",
            ":6: HW-008: esp32-wroom-32 has no bus uart0 of the type uart",
        ),
        (
            "[buses.uart1]\ntype = \"uart\"\nbaud = 9600\nbind = {}",
            ":8: HW-007: the bus uart1 also needs at least one of: tx, rx. Write `bind = { tx = ..., rx = ... }`",
        ),
        (
            "[buses.uart1]\ntype = \"uart\"\nbaud = 9600\nbind = { tx = 35 }",
            ":8: HW-001: tx of uart1 has to drive GPIO35, which is only an input",
        ),
        (
            "[buses.uart1]\ntype = \"uart\"\nbaud = 9600\nbind = { tx = 1 }",
            ":8: HW-003: GPIO1 is taken by the serial console",
        ),
        (
            "[buses.uart1]\ntype = \"uart\"\nbaud = 1000000\nbind = { tx = 4 }",
            ":7: baud in [buses.uart1] has to be a number from 300 to 921600",
        ),
        (
            "[buses.uart1]\ntype = \"uart\"\nbaud = 9600\nparity = \"mark\"\nbind = { tx = 4 }",
            ":8: parity has to be \"none\", \"even\" or \"odd\"",
        ),
        (
            "[buses.spi2]\ntype = \"spi\"\nbind = { sck = 18 }",
            ":7: HW-007: the bus spi2 also needs at least one of: mosi, miso",
        ),
        (
            "[buses.spi2]\ntype = \"spi\"\nbind = { mosi = 23 }",
            ":7: HW-007: the bus spi2 also needs the binding sck",
        ),
        (
            "SPI[devices.a]\ndriver = \"auris-spi-device\"\nbind = { bus = \"spi2\" }",
            ":10: HW-007: auris-spi-device also needs the binding cs",
        ),
        (
            "SPI[devices.a]\ndriver = \"auris-spi-device\"\nbind = { bus = \"spi2\", cs = 16 }",
            ":8: frequency_hz in [devices.a] is missing. It has to be a number from 100000 to 10000000",
        ),
        (
            "SPI[devices.a]\ndriver = \"auris-spi-device\"\nbind = { bus = \"spi2\", cs = 23 }",
            ":10: HW-003: GPIO23 is taken by mosi of spi2",
        ),
        (
            "[devices.a]\ndriver = \"auris-pwm\"\nbind = { output = 25 }",
            ":5: frequency_hz in [devices.a] is missing. It has to be a number from 10 to 40000",
        ),
        (
            "[devices.a]\ndriver = \"auris-pulse-input\"\nbind = { input = 34 }\npull = \"up\"",
            ":8: HW-001: GPIO34 has no pull-up or pull-down",
        ),
    ] {
        let rest = rest
            .replacen("I2C", I2C, usize::from(rest.starts_with("I2C")))
            .replacen("SPI", SPI, usize::from(rest.starts_with("SPI")))
            .replace("FAST", &fast)
            .replace("LED", LED)
            .replace("BUTTON", BUTTON)
            .replace("SENSOR", SENSOR)
            .replace("VOLTAGE", VOLTAGE);
        let error = match read(APP, &format!("{BOARD}{rest}\n"), TARGETS) {
            Ok(_) => panic!("accepted:\n{rest}"),
            Err(refused) => lines(&refused.problems),
        };
        let message = match message.starts_with(':') {
            true => format!("board.toml{message}"),
            false => message.to_owned(),
        };
        assert!(error.starts_with(&message), "{message}\nis not in\n{error}");
        assert!(!error.contains('\n'), "{error}");
    }
}

/// The numbers next to those that are refused above.
#[test]
fn pull_ups_at_the_limits_are_accepted() {
    for (frequency, ohms) in [
        (100_000, 1000),
        (100_000, 23_500),
        (400_000, 1000),
        (400_000, 7000),
    ] {
        let board = format!(
            "{BOARD}[buses.i2c0]\ntype = \"i2c\"\nbind = {{ sda = 21, scl = 22 }}\nfrequency_hz = {frequency}\npull_up_ohms = {ohms}\n"
        );
        if let Err(refused) = read(APP, &board, TARGETS) {
            panic!("{}", lines(&refused.problems));
        }
    }
}

/// It does not take one of the four places for frequencies, and the advice does not name it.
#[test]
fn a_wrong_pwm_frequency_is_reported_as_what_it_is() {
    let pins = [4, 13, 14, 16, 17];
    let refused = |settings: [&str; 5]| {
        let outputs = pins.iter().zip(settings).map(|(pin, setting)| {
            format!(
                "[devices.out{pin}]\ndriver = \"auris-pwm\"\nbind = {{ output = {pin} }}\n{setting}\n"
            )
        });
        let board = format!("{BOARD}{}", outputs.collect::<String>());
        lines(&read(APP, &board, TARGETS).unwrap_err().problems)
    };
    let [a, b, c, d] = [10, 20, 30, 40].map(|hz| format!("frequency_hz = {hz}"));
    let wanted = "a number from 10 to 40000";
    for wrong in ["", "frequency_hz = \"50\"", "frequency_hz = 9"] {
        for settings in [[&a, &b, &c, &d, wrong], [wrong, &a, &b, &c, &d]] {
            let text = refused(settings);
            assert!(text.contains(wanted), "{text}");
            assert_eq!(text.lines().count(), 1, "{text}");
        }
    }
}

#[test]
fn all_problems_are_reported_at_once() {
    let device = |name: &str, pin| {
        format!("[devices.{name}]\ndriver = \"auris-gpio-led\"\nbind = {{ output = {pin} }}\n")
    };
    let board = [BOARD, &device("a", 34), &device("b", 23), &device("c", 6)].concat();
    let problems = read(APP, &board, TARGETS).unwrap_err().problems;
    let codes: Vec<_> = problems.iter().map(|p| p.code.unwrap()).collect();
    assert_eq!(codes, ["HW-001", "HW-002"]);
}

/// They do not work yet, so nobody should think that they are on.
#[test]
fn services_are_refused() {
    for (service, message) in [
        (
            "ble",
            "auris.toml:5: the service ble is planned and does not work yet. Remove it",
        ),
        ("wifi", "auris.toml:5: unknown setting wifi in [services]"),
    ] {
        let app = format!("{APP}[services.{service}]\n");
        let error = lines(&read(&app, BOARD, TARGETS).unwrap_err().problems);
        assert!(error.starts_with(message), "{error}");
    }
}

/// A profile with one size does not need it, and one with two has no default that could surprise.
#[test]
fn a_flash_size_has_to_belong_to_the_profile() {
    let with = |lines: &str| APP.replace("profile = \"micro\"", lines);
    for (settings, name) in [
        ("profile = \"micro\"", "micro"),
        ("profile = \"micro\"\nflash_size = \"2MB\"", "micro"),
        ("profile = \"nano\"", "nano"),
        ("profile = \"nano\"\nflash_size = \"256KB\"", "nano"),
        (
            "profile = \"lite\"\nflash_size = \"1MB\"",
            "lite with 1MB of flash",
        ),
        (
            "profile = \"lite\"\nflash_size = \"512KB\"",
            "lite with 512KB of flash",
        ),
    ] {
        let project = read(&with(settings), BOARD, TARGETS).unwrap();
        assert_eq!(project.profile_name(), name);
    }
    for (settings, message) in [
        (
            "profile = \"lite\"",
            "auris.toml:3: the profile lite needs a flash_size, which is 1MB or 512KB",
        ),
        (
            "profile = \"lite\"\nflash_size = \"2MB\"",
            "auris.toml:4: the profile lite takes 1MB or 512KB of flash, not 2MB",
        ),
        (
            "profile = \"lite\"\nflash_size = \"1024KB\"",
            "auris.toml:4: the profile lite takes 1MB or 512KB of flash, not 1024KB",
        ),
        (
            "profile = \"lite\"\nflash_size = 1",
            "auris.toml:4: flash_size in [app] has to be text",
        ),
        (
            "profile = \"micro\"\nflash_size = \"4MB\"",
            "auris.toml:4: the profile micro takes 2MB of flash, not 4MB",
        ),
        (
            "profile = \"nano\"\nflash_size = \"32KB\"",
            "auris.toml:4: the profile nano takes 256KB of flash, not 32KB",
        ),
        (
            "profile = \"edge\"\nflash_size = \"256KB\"",
            "auris.toml:3: the profile edge is planned and does not work yet. Use nano, lite or micro",
        ),
    ] {
        let error = lines(&read(&with(settings), BOARD, TARGETS).unwrap_err().problems);
        assert!(error.starts_with(message), "{error}");
    }
}

/// HW-008 for the profile and the chip, which needs targets that do not exist.
#[test]
fn profile_target_and_driver_have_to_fit() {
    let (id, text) = TARGETS[0];
    let small = text.replace("\"4MB\"", "\"1MB\"");
    let error = lines(&read(APP, BOARD, &[(id, &small)]).unwrap_err().problems);
    let message = "auris.toml:3: HW-008: the profile micro needs 2048 KiB of flash, but esp32-wroom-32 has 1024 KiB";
    assert!(error.starts_with(message), "{error}");
    let enough = text.replace("\"4MB\"", "\"2MB\"");
    assert!(read(APP, BOARD, &[(id, &enough)]).is_ok());

    let lite = |size: &str| {
        let line = format!("profile = \"lite\"\nflash_size = \"{size}\"");
        APP.replace("profile = \"micro\"", &line)
    };
    assert_eq!(
        read(&lite("1MB"), BOARD, &[(id, &small)])
            .unwrap()
            .flash_size
            .layout,
        "lite-1m"
    );
    let tiny = text.replace("\"4MB\"", "\"512KB\"");
    let error = lines(
        &read(&lite("1MB"), BOARD, &[(id, &tiny)])
            .unwrap_err()
            .problems,
    );
    let message = "auris.toml:4: HW-008: the profile lite needs 1024 KiB of flash, but esp32-wroom-32 has 512 KiB. Choose a smaller flash size or another target";
    assert_eq!(error, message);
    assert_eq!(
        read(&lite("512KB"), BOARD, &[(id, &tiny)])
            .unwrap()
            .flash_size
            .layout,
        "lite-512k"
    );

    let nano = APP.replace("\"micro\"", "\"nano\"");
    let smallest = text.replace("\"4MB\"", "\"256KB\"");
    let project = read(&nano, BOARD, &[(id, &smallest)]).unwrap();
    assert_eq!(project.flash_size.layout, "nano");
    let less = text.replace("\"4MB\"", "\"128KB\"");
    let error = lines(&read(&nano, BOARD, &[(id, &less)]).unwrap_err().problems);
    let message = "auris.toml:3: HW-008: the profile nano needs 256 KiB of flash, but esp32-wroom-32 has 128 KiB. Choose a smaller profile or another target";
    assert_eq!(error, message);

    let other = text.replace("chip = \"esp32\"", "chip = \"esp32c6\"");
    let board = example("HW-101-pass.toml").unwrap();
    let error = lines(&read(APP, &board, &[(id, &other)]).unwrap_err().problems);
    let message =
        "HW-008: the driver auris-gpio-led does not support the chip esp32c6, only: esp32";
    assert!(error.contains(message), "{error}");
}

#[test]
fn wrong_target_files_are_refused() {
    let (id, text) = TARGETS[0];
    for (from, to, message) in [
        (
            "schema = 1",
            "schema = 2",
            ": this file has schema = 2, but this version of Auris knows only 1",
        ),
        (
            "cores = 2",
            "core = 2",
            ": unknown setting core in [target]",
        ),
        (
            "\"4MB\"",
            "\"4 MB\"",
            ": flash_size is 4 MB. Write it like 4MB or 512KB",
        ),
        (
            "flash = [6,",
            "flash = [24,",
            ": flash has GPIO24, which is not in available",
        ),
        (
            "console = [1, 3]",
            "console = [1, 300]",
            ": console in [pins] has to be a list of pin numbers",
        ),
        (
            "[32, 39]]",
            "[32]]",
            ": edge_groups in [pins] has to be a list like",
        ),
        (
            "\n5 = ",
            "\n24 = ",
            ": strapping has 24, which is not in available",
        ),
    ] {
        assert!(text.contains(from), "{from}");
        let before = text.split(from).next().unwrap();
        let line = 1 + before.matches('\n').count() + usize::from(from.starts_with('\n'));
        let target = text.replacen(from, to, 1);
        let error = lines(&read(APP, BOARD, &[(id, &target)]).unwrap_err().problems);
        let message = format!("targets/{id}.toml:{line}{message}");
        assert!(error.starts_with(&message), "{message}\nis not in\n{error}");
    }
}

/// The code for the chip has a list of its own, because it cannot read files.
#[test]
fn the_target_file_and_the_chip_code_agree_on_pins() {
    let pins = read(APP, BOARD, TARGETS).unwrap().target.pins;
    for &pin in &pins.available {
        let taken = pins.flash.contains(&pin) || pins.console.contains(&pin);
        assert_eq!(Pin::new(pin).is_none(), taken, "GPIO{pin}");
        if let Some(chip) = Pin::new(pin) {
            assert_eq!(chip.is_input_only(), pins.input_only.contains(&pin));
        }
    }
    // The chip also has GPIO37 and 38, but the module has no contact for them.
    let chip: BTreeSet<_> = (0..=255).filter_map(Pin::new).map(Pin::number).collect();
    let module: BTreeSet<_> = pins.available.iter().copied().collect();
    assert_eq!(chip.difference(&module).collect::<Vec<_>>(), [&37, &38]);
}

/// The drivers refuse other pins and frequencies when the program runs, which is too late.
#[test]
fn the_target_file_and_the_drivers_agree_on_buses_and_the_adc() {
    let target = read(APP, BOARD, TARGETS).unwrap().target;
    for &pin in &target.pins.available {
        let on_adc1 = adc::channel(pin).is_some();
        assert_eq!(on_adc1, target.pins.adc1.contains(&pin), "GPIO{pin}");
    }
    let buses = target.buses.iter();
    let buses: Vec<_> = buses
        .map(|b| (b.name.as_str(), b.kind.as_str(), b.frequency_hz.clone()))
        .collect();
    let expected = [
        ("i2c0", "i2c", Some(FREQUENCIES_HZ)),
        ("i2c1", "i2c", Some(FREQUENCIES_HZ)),
        ("uart1", "uart", Some(uart::BAUDS)),
        ("uart2", "uart", Some(uart::BAUDS)),
        ("spi2", "spi", Some(spi::FREQUENCIES_HZ)),
        ("spi3", "spi", Some(spi::FREQUENCIES_HZ)),
        ("onewire0", "one-wire", None),
        ("onewire1", "one-wire", None),
    ];
    assert_eq!(buses, expected);
    assert_eq!(one_wire::BUSES, 2);
    let shared = &target.shared;
    assert_eq!(shared.pwm_outputs, usize::from(pwm::OUTPUTS));
    assert_eq!(shared.pwm_frequencies, usize::from(pwm::TIMERS));
    assert_eq!(shared.pulse_inputs, usize::from(pulse::INPUTS));
    // `BitLine` has the whole of I2S1.
    assert_eq!(shared.bit_outputs, 1);
}

/// The limits of the two drivers whose settings do not depend on a bus.
#[test]
fn the_settings_and_the_chip_code_agree_on_pwm_and_pulses() {
    let refused = |driver: &str, rest: &str| {
        let board = format!("{BOARD}[devices.a]\ndriver = \"{driver}\"\n{rest}\n");
        read(APP, &board, TARGETS).is_err()
    };
    let limits = |driver: &str, rest: &str, range: RangeInclusive<u32>| {
        for (number, wrong) in [
            (range.start() - 1, true),
            (*range.start(), false),
            (*range.end(), false),
            (range.end() + 1, true),
        ] {
            let rest = format!("{rest} = {number}");
            assert_eq!(refused(driver, &rest), wrong, "{driver} {number}");
        }
    };
    let pwm = "bind = { output = 4 }\nfrequency_hz";
    limits("auris-pwm", pwm, pwm::FREQUENCIES_HZ);
    let pulse = "bind = { input = 4 }\nlongest_us";
    limits("auris-pulse-input", pulse, pulse::LONGEST_US);
}

/// A pin that is missing in one of these lists would switch off a check for it, so they are
/// here a second time.
#[test]
fn the_target_file_has_every_special_pin() {
    let pins = read(APP, BOARD, TARGETS).unwrap().target.pins;
    assert_eq!(pins.adc1, [32, 33, 34, 35, 36, 39]);
    assert_eq!(pins.adc2, [0, 2, 4, 12, 13, 14, 15, 25, 26, 27]);
    assert_eq!(pins.adc_glitch, [36, 39]);
    assert_eq!(pins.edge_groups, [[0, 31], [32, 39]]);
    let strapping: Vec<_> = pins.strapping.iter().map(|(pin, _)| *pin).collect();
    assert_eq!(strapping, [0, 2, 5, 12, 15]);
}

/// The board file of the test bench, as the example uses it. HW-005 only looks at analog inputs, but
/// the bench keeps every pin off the second ADC.
#[test]
fn the_bench_passes_without_a_warning() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/esp32/bench");
    let project = auris_board::read(&folder).unwrap();
    assert_eq!(project.warnings, []);
    assert_eq!(project.board.devices.len(), 7);
    let text = fs::read_to_string(folder.join(&project.board_file)).unwrap();
    let binds = text.lines().filter(|line| line.starts_with("bind = "));
    let numbers = binds.flat_map(|line| line.split(|c: char| !c.is_ascii_alphanumeric()));
    let pins: Vec<u8> = numbers.filter_map(|word| word.parse().ok()).collect();
    assert_eq!(pins, [21, 22, 32, 33, 23, 19, 18, 34]);
    let adc2 = &project.target.pins.adc2;
    assert!(!pins.iter().any(|pin| adc2.contains(pin)));
}

/// The whole module, because a mistake in it could switch something on at the start. If a change
/// is wanted, check each line of tests/module.txt against the board file. That the module
/// compiles is tested in examples/esp32/board-test, which has the first part of this board.
#[test]
fn the_module_is_as_expected() {
    let mut board =
        include_str!("../../../examples/esp32/board-test/boards/unwired.toml").to_owned();
    board += r#"
[buses.i2c1]
type = "i2c"
bind = { scl = 18, sda = 19 }
frequency_hz = 400000

[devices.door]
driver = "auris-gpio-button"
bind = { input = 35 }
wake = true
"#;
    let project = read(APP, &board, TARGETS).unwrap();
    // Cargo builds again when one of these changes.
    let files = [SETTINGS, "board.toml", "boards/calibration.toml"];
    assert_eq!(project.files, files);
    let code = project.module();
    let expected = include_str!("module.txt");
    assert!(code == expected, "the module is now:\n{code}");
}

#[test]
fn the_module_with_every_peripheral_is_as_expected() {
    let project = read(APP, include_str!("io.toml"), TARGETS).unwrap();
    assert_eq!(lines(&project.warnings), "");
    let code = project.module();
    let expected = include_str!("io.txt");
    assert!(code == expected, "the module is now:\n{code}");
}
