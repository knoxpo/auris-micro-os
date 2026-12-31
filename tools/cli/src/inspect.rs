//! `auris inspect`: the pins of a project, and what takes its memory.

use std::fmt::Write;

use auris_board::{Board, Target};

use crate::{
    build,
    commands::Options,
    output::{Failure, array, object, print_error, string},
    project::{self, problems_json},
};

/// One pin of the module, and what the board file does with it.
struct Pin {
    number: u8,
    user: User,
    /// What to know before something is connected.
    notes: Vec<String>,
}

enum User {
    Free,
    /// Not for devices: why.
    Reserved(&'static str),
    /// Device or bus, and what it calls the pin.
    Used(String, String),
}

pub fn pins(_: &Options, json: bool) -> Result<String, Failure> {
    let project = project::find(&project::here()?)?;
    let files = &project.files;
    let pins = pins_of(&files.board, &files.target);
    if json {
        return Ok(object(&[
            ("ok", "true".into()),
            ("board", string(&files.board_file)),
            ("target", string(project.target())),
            (
                "pins",
                array(pins.iter().map(|pin| pin.json(&files.target))),
            ),
            ("warnings", problems_json(&files.warnings)),
        ]));
    }
    project.show_warnings();
    let title = format!("Pins of {}, with {}", project.target(), files.board_file);
    Ok(format!("{title}\n\n{}", text(&pins, &files.board)))
}

fn pins_of(board: &Board, target: &Target) -> Vec<Pin> {
    let user = |number: u8| {
        let buses = board.buses.iter().flat_map(|bus| {
            let pins = bus.pins.iter();
            pins.map(|(binding, pin)| (&bus.name, *binding, *pin))
        });
        let devices = board.devices.iter().flat_map(|d| {
            let pins = d.pins.iter();
            pins.map(|(binding, pin)| (&d.name, binding.as_str(), *pin))
        });
        let mut users = buses.chain(devices);
        let user = users.find(|(_, _, pin)| *pin == number);
        match user {
            Some((name, binding, _)) => User::Used(name.clone(), binding.into()),
            None if target.pins.flash.contains(&number) => User::Reserved("flash"),
            None if target.pins.console.contains(&number) => User::Reserved("serial console"),
            None => User::Free,
        }
    };
    let pins = target.pins.available.iter();
    pins.map(|&number| Pin {
        number,
        user: user(number),
        notes: notes(number, target),
    })
    .collect()
}

fn notes(number: u8, target: &Target) -> Vec<String> {
    let pins = &target.pins;
    let mut notes = Vec::new();
    if pins.input_only.contains(&number) {
        notes.push("only an input, without pull-up and pull-down".into());
    }
    if pins.adc1.contains(&number) {
        notes.push("can measure a voltage".into());
    }
    if pins.adc_glitch.contains(&number) {
        notes.push("sees a short false pulse when the ADC powers up".into());
    }
    if let Some((_, effect)) = pins.strapping.iter().find(|(pin, _)| *pin == number) {
        notes.push(format!("at a reset, {effect}"));
    }
    notes
}

impl Pin {
    fn used_by(&self) -> String {
        match &self.user {
            User::Free => "free".into(),
            User::Reserved(why) => (*why).into(),
            User::Used(name, binding) => format!("{name} ({binding})"),
        }
    }

    fn json(&self, target: &Target) -> String {
        let pins = &target.pins;
        let null = || "null".to_owned();
        let (state, name, binding) = match &self.user {
            User::Free => ("free", null(), null()),
            User::Reserved(why) => ("reserved", string(why), null()),
            User::Used(name, binding) => ("used", string(name), string(binding)),
        };
        let adc = match self.number {
            n if pins.adc1.contains(&n) => "1".into(),
            n if pins.adc2.contains(&n) => "2".into(),
            _ => null(),
        };
        object(&[
            ("gpio", self.number.to_string()),
            ("state", string(state)),
            ("used_by", name),
            ("binding", binding),
            (
                "input_only",
                pins.input_only.contains(&self.number).to_string(),
            ),
            ("adc", adc),
            ("notes", array(self.notes.iter().map(|note| string(note)))),
        ])
    }
}

fn text(pins: &[Pin], board: &Board) -> String {
    let widths = pins.iter().map(|pin| pin.used_by().len());
    let width = widths.max().unwrap_or(0).max("used by".len());
    let mut out = format!("GPIO  {:<width$}  good to know", "used by");
    for pin in pins {
        let row = format!(
            "\n{:>4}  {:<width$}  {}",
            pin.number,
            pin.used_by(),
            pin.notes.join("; ")
        );
        out += row.trim_end();
    }
    for bus in &board.buses {
        let speed = bus.speed.map(|(speed, unit)| format!(" at {speed} {unit}"));
        let speed = speed.unwrap_or_default();
        // A serial line has one device, which has no entry of its own.
        if bus.kind == "uart" {
            let _ = write!(out, "\n\n{}{speed}", bus.name);
            continue;
        }
        let devices = board.devices.iter().filter(|d| d.place == bus.name);
        let devices: Vec<_> = devices.map(|d| d.name.as_str()).collect();
        let devices = match devices[..] {
            [] => "no devices".into(),
            _ => devices.join(", "),
        };
        let _ = write!(out, "\n\nOn {}{speed}: {devices}", bus.name);
    }
    out
}

pub fn memory(options: &Options, json: bool) -> Result<String, Failure> {
    let (project, report, refused) = build::measure(options.has("--locked"), json)?;
    if json {
        let mut fields = vec![
            ("ok", "true".into()),
            ("name", string(&project::name(&project.folder))),
            refused_field(refused.as_ref()),
        ];
        fields.extend(report.memory_fields());
        return Ok(object(&fields));
    }
    show_refused(refused.as_ref());
    Ok(report.memory_text())
}

/// Why `auris build` would not take the program, for JSON.
pub fn refused_field(refused: Option<&Failure>) -> (&'static str, String) {
    let reason = refused.map_or("null".into(), |failure| string(failure.message()));
    ("build_refused", reason)
}

pub fn show_refused(refused: Option<&Failure>) {
    if let Some(failure) = refused {
        print_error(&format!(
            "warning: `auris build` refuses this program: {}",
            failure.message()
        ));
    }
}
