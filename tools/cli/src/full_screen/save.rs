//! Writes the output to a file, as plain text without colours.

use std::{
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
};

use super::log::Log;
use crate::output::Failure;

/// Writes every line as soon as it is complete.
pub struct Recorder {
    pub path: PathBuf,
    file: File,
    /// The number of the first line that is not in the file yet.
    next: u64,
}

impl Recorder {
    pub fn new(path: &Path) -> Result<Self, Failure> {
        let file = File::create_new(path).map_err(|e| failed(path, &e))?;
        Ok(Self {
            path: path.to_owned(),
            file,
            next: 0,
        })
    }

    pub fn write(&mut self, log: &Log) -> Result<(), Failure> {
        let mut text = String::new();
        for number in self.next.max(log.first())..log.finished() {
            text += &log.line(number).expect("it is there").text;
            text.push('\n');
        }
        self.next = log.finished();
        let written = self.file.write_all(text.as_bytes());
        written.map_err(|e| failed(&self.path, &e))
    }

    /// Also writes a last line without an end.
    pub fn finish(mut self, log: &Log) -> Result<(), Failure> {
        self.write(log)?;
        let last = log
            .line(self.next)
            .map_or(String::new(), |l| l.text.clone() + "\n");
        let written = self.file.write_all(last.as_bytes());
        written.map_err(|e| failed(&self.path, &e))
    }
}

/// Before anything else happens, so that nobody loses an old file or finds out too late. It leaves
/// no file, because the command may still fail before there is any output.
pub fn check(path: &Path) -> Result<(), Failure> {
    if path.symlink_metadata().is_ok() {
        return Err(Failure::usage(format!(
            "{} exists already. Give --save the name of a new file",
            path.display()
        )));
    }
    let folder = path.parent().filter(|f| !f.as_os_str().is_empty());
    if folder.is_some_and(|folder| !folder.is_dir()) {
        return Err(Failure::usage(format!(
            "there is no folder for {}",
            path.display()
        )));
    }
    // Only an attempt shows whether the folder can be written.
    let attempt = File::create_new(path).and_then(|_| fs::remove_file(path));
    attempt.map_err(|e| failed(path, &e))
}

fn failed(path: &Path, e: &io::Error) -> Failure {
    Failure::failed(format!(
        "cannot write the output to {}: {e}",
        path.display()
    ))
}

/// Writes all that is still there to a new file in this folder, and returns its name.
pub fn all(log: &Log, folder: &Path) -> io::Result<String> {
    let mut number = 1;
    let (name, file) = loop {
        let name = format!("auris-monitor-{number}.log");
        match File::create_new(folder.join(&name)) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => number += 1,
            file => break (name, file?),
        }
    };
    let mut file = BufWriter::new(file);
    for number in log.first()..log.end() {
        writeln!(file, "{}", log.line(number).expect("it is there").text)?;
    }
    file.flush()?;
    Ok(name)
}
