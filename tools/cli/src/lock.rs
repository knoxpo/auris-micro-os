//! One `auris` at a time on a board: `test`, `bench` and `flash` lock a file in `~/.auris/locks` for
//! the port. scripts/board.py takes the same file, so that the scripts of this repository and `auris`
//! see each other. Who waits has no order.

use std::{
    env, fs,
    io::{self, Write},
    path::Path,
    process,
};

use crate::{
    output::{Failure, print_error},
    toolchain,
};

/// scripts/board.py names here the locks that it holds for what it runs, separated by commas.
const TAKEN: &str = "AURIS_PORT_LOCKED";

/// Free again when it is dropped, or when the program ends in whatever way.
pub struct Lock {
    _file: Option<fs::File>,
}

/// scripts/board.py makes the same name of a port. macOS has two names for each, `cu.` and `tty.`.
fn key(port: &Path) -> String {
    let real = port.canonicalize();
    let port = real.as_deref().unwrap_or(port);
    let name = port
        .file_name()
        .unwrap_or(port.as_os_str())
        .to_string_lossy();
    let name = name
        .strip_prefix("cu.")
        .or(name.strip_prefix("tty."))
        .unwrap_or(&name);
    let safe = |c: char| {
        if c.is_ascii_alphanumeric() || c == '-' {
            c
        } else {
            '_'
        }
    };
    name.chars().map(safe).collect()
}

/// Waits until nobody else has the board on this port. `what` is what others are told.
pub fn take(port: &Path, what: &str) -> Result<Lock, Failure> {
    let key = key(port);
    if env::var(TAKEN).is_ok_and(|taken| taken.split(',').any(|held| held == key)) {
        return Ok(Lock { _file: None });
    }
    let folder = toolchain::auris_home()?.join("locks");
    let path = folder.join(format!("{key}.lock"));
    // Beside it, because Windows lets nobody read a locked file.
    let note = folder.join(format!("{key}.who"));
    let failed = |e: io::Error| Failure::failed(format!("cannot lock {}: {e}", path.display()));
    fs::create_dir_all(&folder).map_err(failed)?;
    let mut options = fs::File::options();
    options.read(true).write(true).create(true).truncate(false);
    let file = options.open(&path).map_err(failed)?;
    match file.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => {
            let who = fs::read_to_string(&note).unwrap_or_default();
            let who = if who.is_empty() {
                "another program"
            } else {
                who.trim()
            };
            print_error(&format!(
                "The board on {} is in use by {who}. Waiting for it",
                port.display()
            ));
            file.lock().map_err(failed)?;
        }
        Err(fs::TryLockError::Error(e)) => return Err(failed(e)),
    }
    let here = env::current_dir().unwrap_or_default();
    let about = format!("`{what}` in {}, process {}", here.display(), process::id());
    // Only for the message of others.
    let _ = fs::File::create(&note).and_then(|mut note| note.write_all(about.as_bytes()));
    Ok(Lock { _file: Some(file) })
}

/// Whether somebody has the board. Then its port can be open, and that is no problem for one who
/// waits for the lock.
pub fn is_taken(port: &Path) -> bool {
    let Ok(folder) = toolchain::auris_home() else {
        return false;
    };
    let path = folder.join("locks").join(format!("{}.lock", key(port)));
    let file = fs::File::open(path);
    file.is_ok_and(|file| matches!(file.try_lock(), Err(fs::TryLockError::WouldBlock)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_names_of_a_port_have_one_lock() {
        for (port, name) in [
            ("/no/dev/cu.usbserial-0001", "usbserial-0001"),
            ("/no/dev/tty.usbserial-0001", "usbserial-0001"),
            ("/no/dev/ttyUSB0", "ttyUSB0"),
            ("COM3", "COM3"),
            ("/no/dev/cu.SLAB_USBtoUART", "SLAB_USBtoUART"),
            ("/no/dev/cu.a b.c", "a_b_c"),
        ] {
            assert_eq!(key(Path::new(port)), name, "{port}");
        }
    }
}
