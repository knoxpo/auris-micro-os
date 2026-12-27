//! Finds the board's serial port, and makes sure that no other program uses it.

use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

use crate::{output::Failure, prompt};

/// How the names of USB adapters start on macOS and Linux.
#[cfg(unix)]
const ADAPTERS: &[&str] = if cfg!(target_os = "macos") {
    &["cu.usbserial", "cu.wchusbserial", "cu.SLAB_USBtoUART"]
} else {
    &["ttyUSB", "ttyACM"]
};

/// The port in --port or AURIS_PORT, or else the only USB adapter.
pub fn choose(option: Option<&str>) -> Result<PathBuf, Failure> {
    let variable = env::var_os("AURIS_PORT").filter(|port| !port.is_empty());
    let Some(port) = option.map(PathBuf::from).or(variable.map(PathBuf::from)) else {
        return only(adapters());
    };
    if cfg!(windows) && exists(&port) {
        return Ok(port);
    }
    if cfg!(unix) && exists(&port) {
        // Other programs do not run in this folder.
        return std::path::absolute(&port)
            .map_err(|e| Failure::failed(format!("cannot use {}: {e}", port.display())));
    }
    Err(Failure::device(format!(
        "there is no port {}. Connect the board. USB adapters found: {}",
        port.display(),
        list(&adapters())
    )))
}

pub fn exists(port: &Path) -> bool {
    if cfg!(windows) {
        // Windows keeps the names of ports in no folder.
        return adapters().iter().any(|adapter| adapter == port);
    }
    port.exists()
}

/// The same without --port, but a person at a terminal can choose from several adapters, or
/// connect the board now. Reads only names, and opens no port.
pub fn ask() -> Result<PathBuf, Failure> {
    let given = env::var_os("AURIS_PORT").is_some_and(|port| !port.is_empty());
    if given || !prompt::allowed() {
        return choose(None);
    }
    loop {
        let found = adapters();
        if found.len() == 1 {
            return only(found);
        }
        if found.is_empty() {
            let answers = [
                (true, "Look again".into(), "after connecting it".into()),
                (false, "Stop".into(), String::new()),
            ];
            let question = "No board found. Connect it, with a cable that carries data";
            if !prompt::select(question, &answers, None)? {
                return only(found);
            }
            continue;
        }
        let ports: Vec<_> = found
            .iter()
            .map(|port| (port.clone(), port.display().to_string(), String::new()))
            .collect();
        return prompt::select("Which port is the board on?", &ports, None);
    }
}

/// In tests, another folder takes the place of /dev, so that they never find a real board.
#[cfg(unix)]
fn device_folder() -> PathBuf {
    #[cfg(debug_assertions)]
    if let Some(folder) = env::var_os("AURIS_TEST_DEV") {
        return folder.into();
    }
    "/dev".into()
}

/// Windows lists its ports in the registry. The names there do not tell a USB adapter from
/// another port.
#[cfg(windows)]
pub fn adapters() -> Vec<PathBuf> {
    let mut reg = Command::new("reg");
    reg.args(["query", r"HKLM\HARDWARE\DEVICEMAP\SERIALCOMM"]);
    let output = reg.output().map(|output| output.stdout);
    ports_in(&String::from_utf8_lossy(&output.unwrap_or_default()))
}

/// Reads lines such as `    \Device\Silabser0    REG_SZ    COM3`.
#[cfg(any(windows, test))]
fn ports_in(registry: &str) -> Vec<PathBuf> {
    let ports = registry
        .lines()
        .filter_map(|line| line.split_once("REG_SZ"));
    let mut found: Vec<_> = ports.map(|(_, port)| PathBuf::from(port.trim())).collect();
    found.sort();
    found
}

#[cfg(unix)]
pub fn adapters() -> Vec<PathBuf> {
    let mut found: Vec<_> = std::fs::read_dir(device_folder())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| is_adapter(&entry.file_name().to_string_lossy()))
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found
}

#[cfg(unix)]
fn is_adapter(name: &str) -> bool {
    ADAPTERS.iter().any(|start| name.starts_with(start))
}

fn only(mut found: Vec<PathBuf>) -> Result<PathBuf, Failure> {
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err(Failure::device(
            "no USB serial adapter found. Connect the board, with a cable that carries data. If its port has an unusual name, give it with --port",
        )),
        _ => Err(Failure::usage(format!(
            "there are several USB serial adapters: {}. Choose one with --port or AURIS_PORT",
            list(&found)
        ))),
    }
}

pub fn list(ports: &[PathBuf]) -> String {
    if ports.is_empty() {
        return "none".into();
    }
    let ports: Vec<_> = ports.iter().map(|p| p.display().to_string()).collect();
    ports.join(", ")
}

/// Fails if another program has the port open. Without `lsof` it cannot tell, but then
/// opening the port usually fails.
pub fn check_free(port: &Path) -> Result<(), Failure> {
    let mut lsof = Command::new("lsof");
    lsof.args(["-w", "+c0", "-Fpc", "--"]).arg(port);
    lsof.args(second_name(port));
    let Ok(output) = lsof.output() else {
        return Ok(());
    };
    match user(&String::from_utf8_lossy(&output.stdout)) {
        None => Ok(()),
        Some(user) => Err(in_use(port, &user)),
    }
}

/// macOS has two names for every serial port, and `lsof` knows only the one that was opened.
fn second_name(port: &Path) -> Option<String> {
    let port = port.to_str()?;
    let to = |from, to| Some(format!("{to}{}", port.strip_prefix(from)?));
    to("/dev/cu.", "/dev/tty.").or_else(|| to("/dev/tty.", "/dev/cu."))
}

/// The first program in the output of `lsof -Fpc`: a line with p and the process, and one
/// with c and the name.
fn user(output: &str) -> Option<String> {
    let process = output.lines().find_map(|line| line.strip_prefix('p'))?;
    let name = output.lines().find_map(|line| line.strip_prefix('c'));
    Some(format!(
        "{} (process {process})",
        name.unwrap_or("a program")
    ))
}

pub fn not_serial(port: &Path) -> Failure {
    Failure::device(format!("{} is not a serial port", port.display()))
}

/// On Linux, only some users may open a serial port.
pub fn not_allowed(port: &Path) -> Failure {
    Failure::device(format!(
        "you may not open {}. Add yourself to its group, such as with `sudo usermod -aG dialout $USER`, and log in again. `ls -l {0}` shows the group",
        port.display()
    ))
}

pub fn in_use(port: &Path, user: &str) -> Failure {
    Failure::failed(format!(
        "{} is in use by {user}. Close that program and try again",
        port.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_adapter_is_chosen_and_several_are_listed() {
        let port = |name: &str| PathBuf::from(format!("/dev/{name}"));
        let one = port("cu.usbserial-1");
        assert_eq!(only(vec![one.clone()]).unwrap(), one);
        let error = format!("{:?}", only(vec![one, port("cu.usbserial-2")]).unwrap_err());
        assert!(error.contains("code: 2"), "{error}");
        assert!(
            error.contains("/dev/cu.usbserial-1, /dev/cu.usbserial-2"),
            "{error}"
        );
        let error = format!("{:?}", only(vec![]).unwrap_err());
        assert!(error.contains("code: 3"), "{error}");
    }

    #[test]
    fn windows_ports_come_from_the_registry() {
        let text = "\r\nHKEY_LOCAL_MACHINE\\HARDWARE\\DEVICEMAP\\SERIALCOMM\r\n    \\Device\\Silabser0    REG_SZ    COM5\r\n    \\Device\\Serial0    REG_SZ    COM1\r\n\r\n";
        assert_eq!(ports_in(text), ["COM1", "COM5"].map(PathBuf::from));
        assert!(ports_in("").is_empty());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn only_usb_adapters_count() {
        assert!(is_adapter("cu.usbserial-0001") && is_adapter("cu.SLAB_USBtoUART"));
        assert!(!is_adapter("cu.debug-console") && !is_adapter("tty.usbserial-0001"));
    }

    #[test]
    fn both_names_of_a_port_are_checked() {
        let second = |name| second_name(Path::new(name));
        assert_eq!(second("/dev/cu.usb-1").unwrap(), "/dev/tty.usb-1");
        assert_eq!(second("/dev/tty.usb-1").unwrap(), "/dev/cu.usb-1");
        assert_eq!(second("/dev/ttys001"), None);
    }

    #[test]
    fn the_program_that_uses_the_port_is_named() {
        assert_eq!(
            user("p12\nccoolterm\nf3\n").unwrap(),
            "coolterm (process 12)"
        );
        assert_eq!(user(""), None);
    }
}
