//! `auris explain`: what a code means, and why something is in the program. The second comes from
//! the build report.

use std::collections::{HashSet, VecDeque};

use auris_board::{RULES, is_driver};

use crate::{
    build,
    commands::{Options, did_you_mean},
    extras::Found,
    inspect::{refused_field, show_refused},
    output::{Failure, array, object, string},
    packages::Package,
    project::Project,
    report::{Report, Usage, extra_fields},
};

/// One answer, for people and as JSON. A name can have several, such as a device that is called
/// battery.
struct Answer {
    text: String,
    json: String,
}

pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let Some(what) = &options.word else {
        return Err(Failure::usage(
            "what to explain is missing, such as in `auris explain HW-001` or `auris explain auris-kernel`",
        ));
    };
    if what.len() > 3 && what.is_char_boundary(3) && what[..3].eq_ignore_ascii_case("HW-") {
        let answer = rule(what)?;
        return Ok(show(what, &[answer], None, json));
    }
    let (project, report, refused) = build::measure(options.has("--locked"), json)?;
    let answers = answers(what, &project, &report)?;
    if !json {
        show_refused(refused.as_ref());
    }
    Ok(show(what, &answers, refused.as_ref(), json))
}

fn show(what: &str, answers: &[Answer], refused: Option<&Failure>, json: bool) -> String {
    if json {
        return object(&[
            ("ok", "true".into()),
            ("what", string(what)),
            refused_field(refused),
            ("found", array(answers.iter().map(|a| a.json.clone()))),
        ]);
    }
    let texts: Vec<_> = answers.iter().map(|a| a.text.as_str()).collect();
    texts.join("\n\n")
}

fn rule(code: &str) -> Result<Answer, Failure> {
    let Some(rule) = RULES.iter().find(|r| r.code.eq_ignore_ascii_case(code)) else {
        let codes: Vec<_> = RULES.iter().map(|r| r.code).collect();
        return Err(Failure::usage(format!(
            "there is no code {code}. The codes are: {}",
            codes.join(", ")
        )));
    };
    Ok(Answer {
        text: format!("{}: {}\n\n{}", rule.code, rule.about, rule.details),
        json: object(&[
            ("kind", string("check")),
            ("name", string(rule.code)),
            ("about", string(rule.about)),
            ("details", string(&rule.details.replace('\n', " "))),
        ]),
    })
}

fn answers(what: &str, project: &Project, report: &Report) -> Result<Vec<Answer>, Failure> {
    let mut found = Vec::new();
    let extra = report.extras.iter();
    found.extend(
        extra
            .filter(|e| e.name.eq_ignore_ascii_case(what))
            .map(optional),
    );
    let devices = &project.files.board.devices;
    if let Some(device) = devices.iter().find(|d| d.name == what) {
        let file = &project.files.board_file;
        let line = device.line.map_or(String::new(), |n| format!(":{n}"));
        found.push(Answer {
            text: format!(
                "{what} is a device in {file}{line}\n  driver  {}\n  on      {}",
                device.driver, device.place
            ),
            json: object(&[
                ("kind", string("device")),
                ("name", string(what)),
                ("driver", string(&device.driver)),
                ("place", string(&device.place)),
                ("file", string(file)),
                ("line", device.line.map_or("null".into(), |n| n.to_string())),
            ]),
        });
        found.extend(driver_or_packages(&device.driver, report));
    }
    // Programs write the names of packages with _.
    found.extend(driver_or_packages(&what.replace('_', "-"), report));
    if !found.is_empty() {
        return Ok(found);
    }
    let packages = report.packages.iter().map(|p| p.package.name.as_str());
    let known = packages
        .chain(devices.iter().map(|d| d.name.as_str()))
        .chain(report.extras.iter().map(|e| e.name));
    Err(Failure::usage(format!(
        "nothing called {what} was compiled for the chip in this program.{} `auris build` lists what is in it",
        did_you_mean(what, known)
    )))
}

fn driver_or_packages(name: &str, report: &Report) -> Vec<Answer> {
    let packages: Vec<_> = report.packages.iter().map(|p| &p.package).collect();
    let same = report
        .packages
        .iter()
        .filter(|p| p.package.name.replace('_', "-") == name);
    let found: Vec<_> = same
        .map(|usage| package(usage, &packages, devices_of(name, report)))
        .collect();
    if found.is_empty() && is_driver(name) {
        // This one is no package.
        let devices = devices_of(name, report);
        return vec![Answer {
            text: format!(
                "The driver {name} is part of auris itself, and has no package of its own\n  devices   {}",
                device_list(devices)
            ),
            json: object(&[
                ("kind", string("driver")),
                ("name", string(name)),
                ("devices", array(devices.iter().map(|d| string(d)))),
            ]),
        }];
    }
    found
}

fn devices_of<'a>(driver: &str, report: &'a Report) -> &'a [String] {
    let found = report.drivers.iter().find(|(name, _)| *name == driver);
    found.map_or(&[], |(_, devices)| devices)
}

fn device_list(devices: &[String]) -> String {
    match devices {
        [] => "none in the board file, so nothing uses it".into(),
        _ => devices.join(", "),
    }
}

fn package(usage: &Usage, all: &[&Package], devices: &[String]) -> Answer {
    let package = &usage.package;
    let path = path(package, all);
    let named = format!("The package {} {}", package.name, package.version);
    let versions = all.iter().filter(|p| p.name == package.name).count();
    let mut text = if versions > 1 {
        // They look the same in a program, so the report counts all of them for the first.
        format!(
            "{named} was compiled. There are {versions} versions of it, and the build report cannot tell their code apart"
        )
    } else if usage.in_image() {
        format!(
            "{} is in the program\n  takes     {}",
            named.trim_end(),
            usage.takes()
        )
    } else {
        format!(
            "{named} was compiled, but is not in the program, because the linker kept nothing of it"
        )
    };
    text += "\n  why       ";
    text += &match (&path[..], package.version.is_empty()) {
        ([_], true) => "it is Rust's own library".into(),
        ([_], false) => "it is the project itself".into(),
        _ => path.join(" -> "),
    };
    // Who asks for features gets a line of its own.
    let (plain, asking): (Vec<_>, Vec<_>) = package.used_by.iter().partition(|(_, f)| f.is_empty());
    if !plain.is_empty() {
        let names: Vec<_> = plain.iter().map(|(name, _)| name.as_str()).collect();
        text += &format!("\n  used by   {}", names.join(", "));
    }
    for (name, features) in asking {
        text += &format!(
            "\n  used by   {name}, which asks for {}",
            features.join(", ")
        );
    }
    if !package.features.is_empty() {
        text += &format!("\n  features  {}", package.features.join(", "));
    }
    if package.auris && is_driver(&package.name) || !devices.is_empty() {
        text += &format!("\n  devices   {}", device_list(devices));
    }
    let mut fields = vec![("kind", string("package"))];
    fields.extend(usage.fields());
    fields.push(("path", array(path.iter().map(|name| string(name)))));
    fields.push(("devices", array(devices.iter().map(|d| string(d)))));
    Answer {
        text,
        json: object(&fields),
    }
}

/// The shortest way from the project to this package, by who uses whom. Users are known only by
/// name, so if a user is there in two versions, both count.
fn path<'a>(package: &'a Package, all: &[&'a Package]) -> Vec<&'a str> {
    let id = |p: &Package| (p.name.clone(), p.version.clone());
    let mut seen = HashSet::from([id(package)]);
    let mut open = VecDeque::from([vec![package]]);
    while let Some(path) = open.pop_front() {
        let first = path[path.len() - 1];
        if first.used_by.is_empty() {
            return path.iter().rev().map(|p| p.name.as_str()).collect();
        }
        for (user, _) in &first.used_by {
            for next in all.iter().filter(|p| p.name == *user) {
                if seen.insert(id(next)) {
                    let mut path = path.clone();
                    path.push(next);
                    open.push_back(path);
                }
            }
        }
    }
    vec![&package.name]
}

fn optional(extra: &Found) -> Answer {
    let name = extra.name;
    let text = match (&extra.found[..], &extra.asked_by[..]) {
        ([], []) => format!("There is no {name} code in the program, because nothing asks for it"),
        ([], by) => format!(
            "There is no {name} code in the program, although {} asks for it",
            by.join(", ")
        ),
        (found, by) => {
            let by = match by {
                [] => "nothing, so `auris build` refuses it".into(),
                _ => by.join(", "),
            };
            format!(
                "There is {name} code that was compiled for the program\n  found     {}\n  asked by  {by}",
                found.join(", ")
            )
        }
    };
    let mut fields = vec![("kind", string("optional_code"))];
    fields.extend(extra_fields(extra));
    Answer {
        text,
        json: object(&fields),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(name: &str, users: &[&str]) -> Package {
        Package {
            name: name.into(),
            version: "1.0.0".into(),
            used_by: users.iter().map(|u| ((*u).into(), Vec::new())).collect(),
            ..Package::default()
        }
    }

    #[test]
    fn the_shortest_way_from_the_project_is_shown() {
        let all = [
            package("device", &[]),
            package("auris", &["device"]),
            package("kernel", &["auris", "chip"]),
            package("chip", &["auris"]),
            package("list", &["chip", "kernel", "device"]),
            package("side", &["device"]),
            package("leaf", &["side", "kernel"]),
        ];
        let all: Vec<_> = all.iter().collect();
        let of = |i: usize| path(all[i], &all).join(" ");
        assert_eq!(of(0), "device");
        assert_eq!(of(2), "device auris kernel");
        assert_eq!(of(3), "device auris chip");
        assert_eq!(of(4), "device list");
        assert_eq!(of(6), "device side leaf");
    }

    #[test]
    fn two_versions_of_a_package_are_told_apart() {
        // The old version only passes on the new one, as some packages do.
        let old = || Package {
            version: "0.2.0".into(),
            ..package("traits", &["device"])
        };
        let new = || package("traits", &["traits"]);
        let all = [package("device", &[]), old(), new()];
        let all: Vec<_> = all.iter().collect();
        assert_eq!(path(all[2], &all), ["device", "traits", "traits"]);
        // The report has the code of both at the first one, so neither may claim to be left out.
        for package in [old(), new()] {
            let mut usage = Usage::default();
            usage.package = package;
            let text = super::package(&usage, &all, &[]).text;
            assert!(text.contains("There are 2 versions of it"), "{text}");
            assert!(!text.contains("not in the program"), "{text}");
            assert!(text.contains("why       device -> traits"), "{text}");
        }
    }

    #[test]
    fn a_code_is_found_in_any_case() {
        let text = rule("hw-001").ok().unwrap().text;
        assert!(
            text.starts_with("HW-001: An output, a bus or a pull"),
            "{text}"
        );
        let error = rule("HW-999").err().unwrap();
        assert!(error.message().contains("HW-010, HW-101"), "{error:?}");
    }
}
