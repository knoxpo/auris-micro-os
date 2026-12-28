//! Sleep in `auris.toml` and in the board file: each pin that can wake the device or keep its level,
//! each setting that does not pass, and the code that the board module gets for it.

use auris_board::{Project, Refused, SETTINGS, Sleep, TARGETS, lines, read_with};

const APP: &str =
    "schema = 1\n[app]\nprofile = \"micro\"\nboard = \"board.toml\"\n[services.sleep]\n";
const EVERY: &str = "mode = \"deep\"\nwake_every = \"15min\"\n";
const DEEP: &str = "mode = \"deep\"\n";
const BOARD: &str = "schema = 1\n[board]\nname = \"x\"\ntarget = \"esp32-wroom-32\"\n";

/// 5 lines, with `wake` in the last one.
fn button(pin: u8, active_low: bool) -> String {
    let pull = match (pin >= 34, active_low) {
        (true, _) => "none",
        (false, true) => "up",
        (false, false) => "down",
    };
    format!(
        "[devices.button{pin}]\ndriver = \"auris-gpio-button\"\nbind = {{ input = {pin} }}\nactive_low = {active_low}\npull = \"{pull}\"\nwake = true\n"
    )
}

/// 4 lines, with `in_sleep` in the last one.
fn light(pin: u8, in_sleep: &str) -> String {
    format!(
        "[devices.light{pin}]\ndriver = \"auris-gpio-led\"\nbind = {{ output = {pin} }}\nin_sleep = \"{in_sleep}\"\n"
    )
}

fn read(service: &str, devices: &str) -> Result<Project, Refused> {
    let open = |file: &str| match file {
        SETTINGS => Ok(format!("{APP}{service}")),
        "board.toml" => Ok(format!("{BOARD}{devices}")),
        _ => Err("no such file".to_owned()),
    };
    read_with(open, TARGETS)
}

fn accepted(service: &str, devices: &str) -> Sleep {
    let project = read(service, devices)
        .unwrap_or_else(|r| panic!("{service}{devices}: {}", lines(&r.problems)));
    project.board.sleep.unwrap()
}

fn refused(service: &str, devices: &str) -> String {
    match read(service, devices) {
        Ok(_) => panic!("accepted:\n{service}{devices}"),
        Err(refused) => lines(&refused.problems),
    }
}

#[test]
fn each_pin_wakes_the_device_or_says_why_not() {
    const CAN: [u8; 12] = [4, 13, 14, 25, 26, 27, 32, 33, 34, 35, 36, 39];
    const AT_START: [u8; 5] = [0, 2, 5, 12, 15];
    for pin in [
        0, 2, 4, 5, 12, 13, 14, 15, 16, 17, 18, 19, 21, 22, 23, 25, 26, 27, 32, 33, 34, 35, 36, 39,
    ] {
        for active_low in [true, false] {
            let button = button(pin, active_low);
            if CAN.contains(&pin) {
                let sleep = accepted(DEEP, &button);
                let (one, other) = match active_low {
                    true => (sleep.low, sleep.high),
                    false => (sleep.high, sleep.low),
                };
                assert_eq!((one, other), (vec![pin], vec![]));
                continue;
            }
            let why = match AT_START.contains(&pin) {
                true => {
                    ". The chip also reads this pin when it starts, and what it does after deep sleep is not tested yet"
                }
                false => "",
            };
            // Without the service, it is an ordinary button.
            let error = refused(DEEP, &button);
            let expected = format!(
                "board.toml:10: button{pin} cannot wake the chip from deep sleep on pin {pin}{why}. Use one of 4, 13, 14, 25 to 27, 32 to 36 or 39"
            );
            assert_eq!(error, expected);
            let open = |file: &str| match file {
                SETTINGS => Ok(APP.replace("[services.sleep]\n", "")),
                _ => Ok(format!("{BOARD}{button}")),
            };
            let project = read_with(open, TARGETS).unwrap_or_else(|r| panic!("{r:?}"));
            assert_eq!(project.board.sleep, None);
            assert!(!project.module().contains("sleep"));
        }
    }
}

#[test]
fn each_output_keeps_its_level_or_says_why_not() {
    for pin in [
        0, 2, 4, 5, 12, 13, 14, 15, 16, 17, 18, 19, 21, 22, 23, 25, 26, 27, 32, 33,
    ] {
        assert_eq!(accepted(EVERY, &light(pin, "off")).keep, []);
        let light = light(pin, "keep");
        if [4, 13, 14, 25, 26, 27, 32, 33].contains(&pin) {
            assert_eq!(accepted(EVERY, &light).keep, [pin]);
        } else {
            let error = refused(EVERY, &light);
            let start = format!(
                "board.toml:8: light{pin} cannot keep its level in deep sleep on pin {pin}"
            );
            assert!(error.starts_with(&start), "{error}");
            let end = ". Use one of 4, 13, 14, 25 to 27, 32 or 33, or in_sleep = \"off\"";
            assert!(error.ends_with(end), "{error}");
        }
    }
    let error = refused(EVERY, &light(4, "on"));
    assert_eq!(error, "board.toml:8: in_sleep is on. Use off or keep");
    let error = refused(EVERY, &format!("{}in_sleep = \"keep\"\n", button(4, true)));
    assert!(error.contains("unknown setting in_sleep"), "{error}");
}

/// The chip has two ways for low levels, and one of them is needed for all the high ones.
#[test]
fn only_so_many_buttons_to_ground_can_wake_it() {
    let (low, high) = (|pin| button(pin, true), |pin| button(pin, false));
    let two = accepted(DEEP, &(low(4) + &low(13)));
    assert_eq!(two.low, [4, 13]);
    let all: String = [4, 13, 14, 25, 26, 27, 32, 33, 34, 35, 36]
        .map(high)
        .concat();
    let mixed = accepted(DEEP, &(low(39) + &all));
    assert_eq!((mixed.low.len(), mixed.high.len()), (1, 11));

    let more = "can wake the chip from deep sleep. Wire it to 3.3 V, with active_low = false. There is no limit for those";
    let third =
        format!("board.toml:22: button14 is one too many: only two buttons to ground {more}");
    assert_eq!(refused(DEEP, &(low(4) + &low(13) + &low(14))), third);
    let second = |line, pin| {
        format!(
            "board.toml:{line}: button{pin} is one too many: only one button to ground beside those to 3.3 V {more}"
        )
    };
    // In any order.
    let error = refused(DEEP, &(high(4) + &low(13) + &low(14)));
    assert_eq!(error, second(22, 14));
    let error = refused(DEEP, &(low(4) + &high(13) + &low(14)));
    assert_eq!(error, second(22, 14));
    let error = refused(DEEP, &(low(4) + &low(13) + &high(14)));
    assert_eq!(error, second(16, 13));
    // A button that does not wake it does not count.
    let quiet = low(14).replace("wake = true", "wake = false");
    assert_eq!(accepted(DEEP, &(low(4) + &low(13) + &quiet)).low, [4, 13]);
}

#[test]
fn times_have_a_unit_and_limits() {
    let every = |time: &str| format!("{DEEP}wake_every = \"{time}\"\n");
    for (time, seconds) in [
        ("1s", 1),
        ("90s", 90),
        ("15min", 900),
        ("6h", 21_600),
        ("30d", 2_592_000),
        ("2592000s", 2_592_000),
    ] {
        let sleep = accepted(&every(time), "");
        assert_eq!(sleep.wake_every_seconds, Some(seconds), "{time}");
    }
    for time in [
        "0s",
        "2592001s",
        "31d",
        "",
        "15",
        "min",
        "15 min",
        "1.5h",
        "-1s",
        "+1s",
        "15m",
        "15MIN",
        "1h30min",
        "99999999999999999999d",
        "9999999999999999d",
        "15µs",
    ] {
        let error = refused(&every(time), "");
        let expected = format!(
            "auris.toml:7: wake_every is {time}. Write a time from 1s to 30d, as a whole number with s, min, h or d, such as 15min"
        );
        assert_eq!(error, expected);
    }
}

#[test]
fn wrong_settings_are_refused() {
    for (service, message) in [
        (
            "",
            ":5: [services.sleep] needs mode, which is \"light\" or \"deep\"",
        ),
        ("wake_every = \"1s\"\n", ":5: [services.sleep] needs mode"),
        (
            "mode = \"light\"\nwake_every = \"15min\"\n",
            ":7: wake_every is only for the mode deep",
        ),
        (
            "mode = \"light\"\nafter = \"5min\"\n",
            ":7: after is planned and does not work yet. Remove it",
        ),
        (
            "mode = \"off\"\n",
            ":6: there is no mode off. Use light or deep",
        ),
        (
            "mode = \"deep\"\nafter = \"5min\"\n",
            ":7: after is planned and does not work yet. Remove it",
        ),
        (
            "mode = \"deep\"\nwake_at = [\"06:00\"]\n",
            ":7: wake_at is planned",
        ),
        (
            "mode = \"deep\"\noff_at = \"22:00\"\n",
            ":7: off_at is planned",
        ),
        (
            "mode = \"deep\"\nwake = \"1s\"\n",
            ":7: unknown setting wake in [services.sleep]. The settings there are: mode, wake_every",
        ),
        (
            "mode = \"deep\"\nwake_every = 15\n",
            ":7: wake_every in [services.sleep] has to be",
        ),
        (
            DEEP,
            ":5: nothing wakes this device: add wake_every, or wake = true to a button in board.toml",
        ),
    ] {
        let error = refused(service, &light(4, "keep"));
        let message = format!("auris.toml{message}");
        assert!(error.starts_with(&message), "{message}\nis not in\n{error}");
        assert!(!error.contains('\n'), "{error}");
    }
}

/// In light sleep every input wakes it, also those that deep sleep refuses, and more than two to ground.
#[test]
fn light_sleep_has_no_limits_for_buttons() {
    let all: String = [0, 2, 5, 12, 18, 23, 32, 33, 39]
        .map(|pin| button(pin, true))
        .concat();
    let sleep = accepted("mode = \"light\"\n", &all);
    assert!(sleep.light);
    assert_eq!((sleep.high, sleep.low), (vec![], vec![]));
    // And it needs none, because a thread that waits wakes it.
    let project = read("mode = \"light\"\n", "").unwrap();
    let module = project.module();
    assert!(module.contains("            light: true,\n"), "{module}");
}

/// A button that was refused for another reason is not reported as missing.
#[test]
fn a_wrong_device_is_the_only_problem() {
    let error = refused(DEEP, &button(6, true));
    assert!(error.starts_with("board.toml:7: HW-002"), "{error}");
    assert!(!error.contains('\n'), "{error}");
}

/// That this compiles is tested by examples/esp32/sleep-test.
#[test]
fn the_module_sets_the_sleep_up_before_anything_else() {
    let devices = button(4, true) + &button(32, false) + &button(39, false) + &light(33, "keep");
    let module = read(EVERY, &devices).unwrap().module();
    let expected = "            return ::core::option::Option::None;
        }
        // In microseconds. The others have one bit for each GPIO.
        static SLEEP: ::auris::sleep::__Settings = ::auris::sleep::__Settings {
            wake_every: 900000000,
            high: 0x8100000000,
            low: 0x10,
            keep: 0x200000000,
            light: false,
        };
        ::auris::sleep::__set_up(&SLEEP);
        ::core::option::Option::Some(Self {
";
    assert!(module.contains(expected), "{expected}\nis not in\n{module}");
}
