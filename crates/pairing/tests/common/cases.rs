//! Test values, one `name hex` in each line. They come from `label_code.py`, a second version in Python.

use std::{collections::HashMap, process::Command};

pub fn hex(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text
        .chars()
        .map(|c| c.to_digit(16).unwrap() as u8)
        .collect();
    digits.chunks(2).map(|two| two[0] << 4 | two[1]).collect()
}

pub struct Case(HashMap<String, Vec<u8>>);

impl Case {
    pub fn get(&self, name: &str) -> &[u8] {
        &self.0[name]
    }
    pub fn array<const N: usize>(&self, name: &str) -> [u8; N] {
        self.get(name).try_into().unwrap()
    }
}

/// Each case begins with the name of the first line.
pub fn read(text: &str) -> Vec<Case> {
    let mut cases = Vec::new();
    let mut lines = text.lines().map(|line| line.split_once(' ').unwrap());
    let first = lines.clone().next().unwrap().0;
    for (name, value) in &mut lines {
        if name == first {
            cases.push(Case(HashMap::new()));
        }
        let case = &mut cases.last_mut().unwrap().0;
        assert!(case.insert(name.into(), hex(value)).is_none());
    }
    cases
}

/// Lets the second version calculate cases.
pub fn python(arguments: &[&str]) -> Vec<Case> {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/label_code.py");
    let mut command = Command::new("/usr/bin/python3");
    let output = command.arg("-I").arg(script).args(arguments).output();
    let output = output.unwrap();
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{error}");
    read(&String::from_utf8(output.stdout).unwrap())
}
