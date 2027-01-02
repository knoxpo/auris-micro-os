//! Sleep in `auris.toml` and in the board file: each pin that can wake the device or keep its level,
//! each setting that does not pass, and the code that the board module gets for it.

use auris_board::{Project, Refused, SETTINGS, Sleep, TARGETS, lines, read_with};
use auris_clock::TimeOfDay;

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
            ":7: wake_every needs after in the mode light. Without it the device sleeps only while all threads wait, and a thread that waits wakes it itself",
        ),
        (
            "mode = \"light\"\nafter = \"5min\"\n",
            ":5: nothing wakes this device after that time: add wake_every, or a button to board.toml",
        ),
        (
            "mode = \"off\"\n",
            ":6: there is no mode off. Use light or deep",
        ),
        (
            "mode = \"deep\"\nafter = \"5min\"\n",
            ":5: nothing wakes this device: add wake_every, or wake = true to a button in board.toml",
        ),
        (
            "mode = \"light\"\nafter = \"5min\"\noff_mode = \"deep\"\n",
            ":8: off_mode is only for the time between off_at and on_at",
        ),
        (
            "mode = \"deep\"\nwake_every = \"1h\"\ntimed_wake_is_use = false\n",
            ":8: timed_wake_is_use needs after: it says whether a wake-up by time keeps the device awake for that long",
        ),
        (
            "mode = \"deep\"\nafter = \"1min\"\nwake_every = \"1h\"\ntimed_wake_is_use = \"no\"\n",
            ":9: timed_wake_is_use in [services.sleep] has to be",
        ),
        (
            "mode = \"deep\"\nwake = \"1s\"\n",
            ":7: unknown setting wake in [services.sleep]. The settings there are: mode, after, wake_every, wake_at, off_at, on_at, off_mode, timed_wake_is_use",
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
            buttons_high: 0x8100000000,
            buttons_low: 0x10,
            light: false,
            light_when_off: false,
            // In milliseconds, or 0.
            after: 0,
            timed_wake_is_use: true,
        };
        ::auris::sleep::__set_up(&SLEEP);
        ::core::option::Option::Some(Self {
";
    assert!(module.contains(expected), "{expected}\nis not in\n{module}");
}

/// Line 5 of `auris.toml` is `[services.clock]`, 6 its zone, 7 `[services.sleep]`, and 8 the first line of `service`.
fn read_with_clock(service: &str, devices: &str) -> Result<Project, Refused> {
    let app = APP.replace(
        "[services.sleep]\n",
        "[services.clock]\ntime_zone = \"UTC0\"\n[services.sleep]\n",
    );
    let open = |file: &str| match file {
        SETTINGS => Ok(format!("{app}{service}")),
        _ => Ok(format!("{BOARD}{devices}")),
    };
    read_with(open, TARGETS)
}

const NIGHT: &str = "off_at = \"22:00\"\non_at = \"07:00\"\n";

#[test]
fn the_time_without_use_has_limits_of_its_own() {
    let after = |time: &str| format!("mode = \"light\"\nafter = \"{time}\"\n");
    for (time, seconds) in [("10s", 10), ("5min", 300), ("24h", 86_400), ("1d", 86_400)] {
        let sleep = accepted(&after(time), &button(4, true));
        assert_eq!(sleep.after_seconds, Some(seconds), "{time}");
        assert!(sleep.is_by_itself());
    }
    for time in ["9s", "0s", "25h", "2d", "86401s", "5", "5 min"] {
        assert_eq!(
            refused(&after(time), &button(4, true)),
            format!(
                "auris.toml:7: after is {time}. Write a time from 10s to 24h, as a whole number with s, min, h or d, such as 5min"
            )
        );
    }
    // A step wakes it too, and then it needs no button.
    let sleep = accepted(&(after("5min") + "wake_every = \"1h\"\n"), "");
    assert_eq!(sleep.wake_every_seconds, Some(3600));
}

#[test]
fn times_of_day_are_checked() {
    const MANY: &str = "wake_at = [\"01:00\", \"02:00\", \"03:00\", \"04:00\", \"05:00\", \"06:00\", \"07:00\", \"08:00\", \"09:00\"]\n";
    let night = |more: &str| format!("{DEEP}{NIGHT}{more}");
    for (service, message) in [
        (
            format!("{DEEP}off_at = \"22:00\"\n"),
            "9: off_at needs on_at, or the device never comes back by itself",
        ),
        (
            format!("{DEEP}on_at = \"22:00\"\n"),
            "9: on_at needs off_at, or there is nothing to come back from",
        ),
        (
            format!("{DEEP}off_at = \"22:00\"\non_at = \"22:00\"\n"),
            "10: on_at is the same as off_at",
        ),
        (
            format!("{DEEP}off_at = \"24:00\"\non_at = \"07:00\"\n"),
            "9: off_at has \"24:00\". Write a time of day such as \"06:30\"",
        ),
        (
            format!("{DEEP}wake_at = [\"6:30\"]\n"),
            "9: wake_at has \"6:30\". Write a time of day such as \"06:30\"",
        ),
        (format!("{DEEP}{MANY}"), "9: wake_at has more than 8 times"),
        (
            format!("{DEEP}wake_at = [\"08:00\", \"08:00\"]\n"),
            "9: wake_at has the same time twice",
        ),
        (
            night("wake_at = [\"23:00\"]\n"),
            "11: wake_at has a time between off_at and on_at, and then only on_at and a button wake the device",
        ),
        (
            night("off_mode = \"off\"\n"),
            "11: there is no off_mode off. Use light or deep",
        ),
        (
            "mode = \"light\"\nwake_at = [\"08:00\"]\n".to_owned(),
            "9: wake_at needs after in the mode light. Without it the device sleeps only while all threads wait, and a thread that waits wakes it itself",
        ),
    ] {
        match read_with_clock(&service, "") {
            Ok(_) => panic!("accepted:\n{service}"),
            Err(refused) => {
                assert_eq!(lines(&refused.problems), format!("auris.toml:{message}"));
            }
        }
    }
    // Without a zone, no one knows when 22:00 is.
    for (service, key) in [
        (night(""), "off_at"),
        (format!("{DEEP}wake_at = [\"08:00\"]\n"), "wake_at"),
    ] {
        assert_eq!(
            refused(&service, ""),
            format!(
                "auris.toml:7: {key} needs a time zone. Add time_zone to [services.clock], or \"UTC0\""
            )
        );
    }
}

#[test]
fn off_mode_is_the_mode_unless_it_says_something_else() {
    for (mode, off_mode, light, light_when_off, uses_light) in [
        ("deep", "", false, false, false),
        ("light", "", true, true, true),
        ("light", "off_mode = \"deep\"\n", true, false, true),
        ("deep", "off_mode = \"light\"\n", false, true, true),
    ] {
        let service = format!("mode = \"{mode}\"\n{NIGHT}{off_mode}");
        let sleep = read_with_clock(&service, "").unwrap_or_else(|r| panic!("{r:?}"));
        let sleep = sleep.board.sleep.unwrap();
        assert_eq!((sleep.light, sleep.light_when_off), (light, light_when_off));
        assert_eq!(sleep.uses_light(), uses_light);
        assert!(sleep.is_by_itself());
        // Whenever it can sleep deep, the pins for that count.
        let is_deep = !light || !light_when_off;
        let result = read_with_clock(&service, &button(5, true));
        assert_eq!(result.is_err(), is_deep, "{service}");
    }
}

#[test]
fn a_device_that_only_wakes_by_the_clock_gets_a_warning() {
    let warnings = |service: &str| lines(&with_clock(service, "").warnings);
    const START: &str = "only a time of day wakes this device. So it stays awake until something has told it the time";
    let only = format!("{DEEP}wake_at = [\"08:00\"]\n");
    let text = warnings(&only);
    assert!(
        text.starts_with(&format!("auris.toml:9: {START}")),
        "{text}"
    );
    assert_eq!(warnings(&(only.clone() + "wake_every = \"6h\"\n")), "");
    // The same for coming on.
    let night = format!("{DEEP}after = \"5min\"\n{NIGHT}");
    let text = warnings(&night);
    assert!(
        text.starts_with(&format!("auris.toml:11: {START}")),
        "{text}"
    );
    let button = button(4, true);
    assert_eq!(lines(&with_clock(&night, &button).warnings), "");
    // With a button it sleeps, but the time to wake does not come.
    let text = lines(&with_clock(&only, &button).warnings);
    let start = "auris.toml:9: until something has told this device the time, also after an empty battery, only a button wakes it";
    assert!(text.starts_with(start), "{text}");
}

fn with_clock(service: &str, devices: &str) -> Project {
    read_with_clock(service, devices).unwrap_or_else(|r| panic!("{service}{devices}: {r:?}"))
}

#[test]
fn a_button_that_does_not_wake_it_at_night_gets_a_warning() {
    let wakes = button(4, true);
    let quiet = button(4, true).replace("wake = true", "wake = false");
    for (service, devices, warned) in [
        (
            format!("mode = \"light\"\n{NIGHT}off_mode = \"deep\"\n"),
            &quiet,
            true,
        ),
        (format!("{DEEP}{NIGHT}wake_every = \"1h\"\n"), &quiet, true),
        (
            format!("mode = \"light\"\n{NIGHT}off_mode = \"deep\"\n"),
            &wakes,
            false,
        ),
        // Every button ends light sleep.
        (format!("mode = \"light\"\n{NIGHT}"), &quiet, false),
        (
            format!("{DEEP}{NIGHT}wake_every = \"1h\"\noff_mode = \"light\"\n"),
            &quiet,
            false,
        ),
        // No button, so nobody expects one to do it.
        (
            format!("{DEEP}{NIGHT}wake_every = \"1h\"\n"),
            &String::new(),
            false,
        ),
    ] {
        let text = lines(&with_clock(&service, devices).warnings);
        let expected = "auris.toml:9: no button wakes this device between off_at and on_at, because it sleeps deep then. Add wake = true to one in board.toml, if one should";
        assert_eq!(text, if warned { expected } else { "" }, "{service}");
    }
}

#[test]
fn a_device_that_is_awake_most_of_the_time_gets_a_warning() {
    for (after, every, warned) in [
        ("5min", "1min", true),
        ("5min", "5min", true),
        ("5min", "599s", true),
        ("5min", "10min", false),
        ("10s", "15min", false),
    ] {
        for mode in ["light", "deep"] {
            let service =
                format!("mode = \"{mode}\"\nafter = \"{after}\"\nwake_every = \"{every}\"\n");
            let text = lines(&read(&service, "").unwrap().warnings);
            let start = "auris.toml:7: this device is awake most of the time";
            assert_eq!(text.starts_with(start), warned, "{service}{text}");
            assert_eq!(text.is_empty(), !warned, "{service}{text}");
        }
    }
}

#[test]
fn a_wake_up_by_time_is_use_unless_the_settings_say_no() {
    let service = "mode = \"deep\"\nafter = \"5min\"\nwake_every = \"5min\"\n";
    for (line, is_use) in [
        ("", true),
        ("timed_wake_is_use = true\n", true),
        ("timed_wake_is_use = false\n", false),
    ] {
        let project = read(&format!("{service}{line}"), "").unwrap();
        let module = project.module();
        let expected = format!("            timed_wake_is_use: {is_use},\n");
        assert!(module.contains(&expected), "{module}");
        // It is awake for a moment after each step only.
        assert_eq!(lines(&project.warnings).is_empty(), !is_use, "{line}");
    }
}

/// Whether such code is in it is something that only scripts/project_test.sh can test.
#[test]
fn a_program_that_lacks_what_a_setting_needs_gets_a_warning() {
    let night = with_clock(&format!("{DEEP}{NIGHT}"), "");
    let every = read(EVERY, "").unwrap();
    let after = read(&format!("{EVERY}after = \"1min\"\n"), "").unwrap();
    let light = read("mode = \"light\"\n", "").unwrap();
    let clock = with_clock("mode = \"light\"\n", "");
    let never_sleeps = "auris.toml: this device never sleeps.";
    let never_knows = "auris.toml: this device never knows the time, ";
    for (project, sleeps, sets_time, start) in [
        (&every, true, false, ""),
        (&every, false, false, never_sleeps),
        // These sleep without a call.
        (&after, false, false, ""),
        (&light, false, false, ""),
        (&night, true, true, ""),
        (&night, true, false, never_knows),
        (&clock, true, false, never_knows),
        (&clock, true, true, ""),
    ] {
        let text = lines(&project.missing(sleeps, sets_time));
        assert!(text.starts_with(start) && !text.contains('\n'), "{text}");
        assert_eq!(text.is_empty(), start.is_empty(), "{text}");
    }
    let text = lines(&night.missing(true, false));
    assert!(
        text.contains("so it never wakes, goes off or comes on at a time of day"),
        "{text}"
    );
}

/// That this compiles is tested by examples/esp32/schedule-test.
#[test]
fn the_module_hands_the_times_over_after_the_clock() {
    let service = format!("{DEEP}after = \"5min\"\n{NIGHT}wake_at = [\"08:05\", \"18:00\"]\n");
    let project = read_with_clock(&service, "").unwrap_or_else(|r| panic!("{r:?}"));
    let times = project.board.sleep.as_ref().unwrap().times;
    let new = TimeOfDay::new;
    assert_eq!(times.off_on, Some((new(22, 0), new(7, 0))));
    let module = project.module();
    let expected = "
        ::auris::sleep::__set_times(&[::auris::clock::TimeOfDay::new(8, 5), ::auris::clock::TimeOfDay::new(18, 0)], ::core::option::Option::Some((::auris::clock::TimeOfDay::new(22, 0), ::auris::clock::TimeOfDay::new(7, 0))));
        ::auris::sleep::__by_itself();
";
    let at = module.find(expected);
    let at = at.unwrap_or_else(|| panic!("{expected}\nis not in\n{module}"));
    assert!(module.contains("            after: 300000,\n"), "{module}");
    assert!(
        module.find("::auris::clock::__set_up").unwrap() < at,
        "{module}"
    );
}
