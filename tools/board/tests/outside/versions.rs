//! For the tests about two versions of one class.

use auris_board::classes::{Bridge, Classes};

/// Those of an Auris that also has version 2 of the light sensor, which is made up.
pub const NEWER: Classes = Classes {
    traits: &[
        ("sensor.light.v1", "light_sensor::v1::LightSensor"),
        ("sensor.light.v2", "light_sensor::v2::LightSensor"),
        (
            "sensor.light.continuous.v1",
            "light_sensor::v1::ContinuousLight",
        ),
    ],
    bridges: &[Bridge {
        from: "sensor.light.v1",
        makes: &["sensor.light.v2"],
        with: "light_sensor::v2::FromV1",
        keeps: true,
    }],
};

/// The board file of the old and of the new program: only the class differs.
pub fn device(driver: &str, class: &str) -> String {
    format!(
        "[devices.room]\nclass = \"{class}\"\ndriver = \"{driver}\"\nbind = {{ bus = \"i2c0\" }}\naddress = 0x23\n"
    )
}

/// Written before version 2.
pub fn old_program(mut room: impl v1::LightSensor + v1::ContinuousLight) -> [u32; 2] {
    let once = wait(room.measure_light()).unwrap().value.millilux;
    wait(room.start_light()).unwrap();
    [once, wait(room.next_light()).unwrap().value.millilux]
}

/// Uses version 2, and the extra that is still in version 1.
pub fn new_program(mut room: impl v2::LightSensor + v1::ContinuousLight) -> [u32; 3] {
    let [a, b] = wait(room.measure_light_twice())
        .unwrap()
        .map(|l| l.millilux);
    wait(room.start_light()).unwrap();
    [a, b, wait(room.next_light()).unwrap().value.millilux]
}

use crate::device::{
    light_sensor::{v1, v2},
    wait,
};
