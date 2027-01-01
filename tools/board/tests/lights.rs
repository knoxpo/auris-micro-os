//! Lights from packages: `auris-pwm-led`, `auris-rgb-led` and `auris-ws2812` as they are in this repository,
//! and a made-up strip with a size and every kind of option. The modules come from a board file, and the compiler gets them as they are.

#[path = "outside/common.rs"]
mod common;
#[path = "outside/pretended.rs"]
mod pretended;

use auris_device::{
    Error,
    light::v1::{Brightness, Color, Dim, Light, Lights, Rgb},
    wait,
};
use embedded_hal::digital::{InputPin, OutputPin};
use pretended::happened;
pub use pretended::{ThreadCx, device, wiring};

// The names that the board module uses.
extern crate self as acme_strip;
extern crate self as auris;

const LED: &str = include_str!("../../../drivers/pwm-led/Cargo.toml");
const RGB: &str = include_str!("../../../drivers/rgb-led/Cargo.toml");
const WS2812: &str = include_str!("../../../drivers/ws2812/Cargo.toml");
const LAMP: &str = "[devices.lamp]
class = \"light.v1\"
driver = \"auris-pwm-led\"
bind = { output = 25 }
frequency_hz = 1000
active_low = true
";

const STRIP: &str = r#"[package]
name = "acme-strip"
[package.metadata.auris]
schema = 1
kind = "driver"
adi = 2
device = "Strip"
provides = ["light.strip.v1"]
stack_bytes = 0
heap = false
[package.metadata.auris.bind]
data.type = "gpio-output"
ready.type = "gpio-input"
[package.metadata.auris.options]
count = { type = "size", min = 1, max = 300 }
order = { type = "choice", values = ["red-first", "green-first"], default = "green-first" }
spare = { type = "size", min = 0, max = 9, default = 2 }
turned = { type = "flag" }
pause_us = { type = "number", min = 50, max = 300 }
"#;
const ROW: &str = "driver = \"acme-strip\"
bind = { data = 26, ready = 34 }
active_low = true
count = 60
pause_us = 80
turned = true
";

pub struct Bind<D, R> {
    pub data: D,
    pub ready: R,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    RedFirst,
    GreenFirst,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub order: Order,
    pub turned: bool,
    pub pause_us: u32,
}
pub struct Strip<D, R, T, const COUNT: usize, const SPARE: usize> {
    bind: Bind<D, R>,
    _clock: T,
    options: Options,
    lights: [Rgb; COUNT],
}

impl<D: OutputPin, R: InputPin, T, const COUNT: usize, const SPARE: usize>
    Strip<D, R, T, COUNT, SPARE>
{
    pub fn new(bind: Bind<D, R>, clock: T, options: Options) -> Self {
        Self {
            bind,
            _clock: clock,
            options,
            lights: [Rgb::BLACK; COUNT],
        }
    }
}

/// Its pin is on while the first light is.
impl<D: OutputPin, R: InputPin, T, const COUNT: usize, const SPARE: usize> Lights
    for Strip<D, R, T, COUNT, SPARE>
{
    type Value = Rgb;
    fn count(&self) -> usize {
        COUNT
    }
    fn steps(&self) -> u16 {
        255
    }
    async fn write(&mut self, first: usize, values: &[Rgb]) -> Result<(), Error> {
        self.lights[first..first + values.len()].copy_from_slice(values);
        assert!(self.bind.ready.is_high().unwrap());
        let on = self.lights[0] != Rgb::BLACK;
        self.bind.data.set_state(on.into()).map_err(Error::pin)
    }
    async fn fill(&mut self, value: Rgb) -> Result<(), Error> {
        self.write(0, &[value; COUNT]).await
    }
}

mod one_light {
    include!("outside/one_light.rs");
}
mod three_colors {
    include!("outside/three_colors.rs");
}
mod pulses {
    include!("outside/pulses.rs");
}
mod many_lights {
    include!("outside/many_lights.rs");
}

/// One program for every light.
fn signal(mut lamp: impl Light) {
    assert_eq!(lamp.is_on(), None);
    wait(lamp.turn(true)).unwrap();
    wait(lamp.turn(false)).unwrap();
    assert_eq!(lamp.is_on(), Some(false));
}

/// Another one, which needs more.
fn party(mut lamp: impl Light + Dim + Color) {
    wait(lamp.set_color(Rgb::new(255, 0, 0))).unwrap();
    wait(lamp.set_brightness(Brightness::percent(50))).unwrap();
    wait(lamp.turn(true)).unwrap();
}

fn read(row: &str) -> Result<auris_board::Project, String> {
    let packages = [
        ("auris_pwm_led", LED),
        ("auris_rgb_led", RGB),
        ("auris_ws2812", WS2812),
        ("acme_strip", STRIP),
    ];
    common::try_read(&format!("{LAMP}{row}"), &packages)
}

#[test]
fn an_led_and_a_strip_are_one_light_for_the_same_program() {
    let project = read(&format!("[devices.row]\nclass = \"light.color.v1\"\n{ROW}"));
    common::same(
        project,
        "one_light.rs",
        include_str!("outside/one_light.rs"),
    );
    let mut board = one_light::Board::take().unwrap();
    // Off at first, with the output turned around.
    let start = [
        "GPIO25 is PWM output 0 with timer 0, 1000 Hz, true",
        "GPIO26 starts at 1",
        "GPIO34 is an input with None",
    ];
    assert_eq!(happened(), start);
    signal(board.lamp.in_thread(&ThreadCx));
    assert_eq!(happened(), ["GPIO25 is on for 1000", "GPIO25 is on for 0"]);
    signal(board.lamp.in_task());
    assert_eq!(happened().len(), 2);
    signal(board.row.in_thread(&ThreadCx));
    // It is on while the pin is low.
    assert_eq!(happened(), ["GPIO26 is 0", "GPIO26 is 1"]);
    party(board.row.in_thread(&ThreadCx));
    party(board.row.in_task());
}

#[test]
fn three_outputs_are_one_light_with_a_colour() {
    let project = read(
        "[devices.mood]
class = \"light.color.v1\"
driver = \"auris-rgb-led\"
bind = { blue = 27, green = 33, red = 32 }
frequency_hz = 1000
",
    );
    common::same(
        project,
        "three_colors.rs",
        include_str!("outside/three_colors.rs"),
    );
    let mut board = three_colors::Board::take().unwrap();
    // All have the frequency of the lamp, and share its timer.
    let outputs = [(32, 1), (33, 2), (27, 3)];
    let start =
        outputs.map(|(pin, n)| format!("GPIO{pin} is PWM output {n} with timer 0, 1000 Hz, false"));
    assert_eq!(happened()[1..], start);
    party(board.mood.in_thread(&ThreadCx));
    let red = [499, 0, 0];
    let on = [32, 33, 27].map(|pin| format!("GPIO{pin} is on for"));
    let on: Vec<_> = on
        .iter()
        .zip(red)
        .map(|(o, n)| format!("{o} {n}"))
        .collect();
    assert_eq!(happened(), on);
    party(board.mood.in_task());
    assert_eq!(happened(), on);
}

/// The strip of the class that this repository has a driver for, with one output for all its bits.
#[test]
fn a_ws2812_strip_is_one_light_too() {
    const ROW: &str = "driver = \"auris-ws2812\"\nbind = { data = 27 }\nleds = 2\n";
    let project = read(&format!(
        "[devices.row]\nclass = \"light.color.v1\"\n{ROW}timing = \"early\"\n"
    ));
    common::same(project, "pulses.rs", include_str!("outside/pulses.rs"));
    let mut board = pulses::Board::take().unwrap();
    assert_eq!(happened()[1..], ["GPIO27 is for bits"]);
    let sent = |bytes: [u8; 6]| format!("GPIO27 sends {bytes:?}, rests 50 us");
    signal(board.row.in_thread(&ThreadCx));
    assert_eq!(happened(), [sent([255; 6]), sent([0; 6])]);
    party(board.row.in_task());
    assert_eq!(
        happened(),
        ["in a task".into(), sent([0, 127, 0, 0, 127, 0])]
    );

    let two = read(&format!(
        "[devices.a]\n{ROW}[devices.b]\n{}",
        ROW.replace("27", "26")
    ));
    let text = "b needs an output for bits, but the chip has only 1, and another device has it";
    assert!(two.unwrap_err().contains(text));
}

#[test]
fn a_strip_without_a_class_is_a_strip_with_all_its_options() {
    let project = read(&format!("[devices.row]\n{ROW}"));
    common::same(
        project,
        "many_lights.rs",
        include_str!("outside/many_lights.rs"),
    );
    let mut board = many_lights::Board::take().unwrap();
    let cx = ThreadCx;
    let part = board.row.part_in_thread(&cx);
    let options = Options {
        order: Order::GreenFirst,
        turned: true,
        pause_us: 80,
    };
    assert_eq!(part.options, options);
    fn sizes<D, R, T, const A: usize, const B: usize>(_: &Strip<D, R, T, A, B>) -> [usize; 2] {
        [A, B]
    }
    assert_eq!(sizes(&part), [60, 2]);
    let mut row = board.row.in_thread(&cx);
    assert_eq!(row.count(), 60);
    wait(row.write(1, &[Rgb::WHITE; 59])).unwrap();
}
