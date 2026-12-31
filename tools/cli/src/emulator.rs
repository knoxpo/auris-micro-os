//! Espressif's emulator, for `auris test --emulator`. It runs the image of a build as
//! scripts/qemu.py does, with 4 MiB of flash in a file. `auris setup emulator` gets it.

use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, RecvTimeoutError, channel},
    thread,
    time::Duration,
};

use crate::{
    build::Image,
    output::Failure,
    toolchain::{no_start, version},
};

const FLASH: usize = 4 << 20;
/// Behind the flash layout, to see that nothing is written there.
const PATTERN: u8 = 0x55;

/// The same folder as the one of the scripts of the repository.
pub fn folder() -> Result<PathBuf, Failure> {
    let cache = env::var_os("XDG_CACHE_HOME").filter(|folder| !folder.is_empty());
    let cache = cache
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|home| home.join(".cache")))
        .ok_or_else(|| Failure::failed("there is no home folder, so set XDG_CACHE_HOME"))?;
    Ok(cache.join(format!(
        "auris/qemu-esp-develop-{}",
        version("QEMU_VERSION")
    )))
}

pub fn program_in(folder: &Path) -> PathBuf {
    folder.join("qemu/bin/qemu-system-xtensa")
}

/// Whether this program is the emulator of the version that Auris was tested with.
pub fn is_right(program: &Path) -> bool {
    let wanted = format!(
        "(esp_develop_{})",
        version("QEMU_VERSION").replacen('-', "_", 1)
    );
    let output = Command::new(program).arg("--version").output();
    output.is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains(&wanted))
}

pub fn find() -> Result<PathBuf, Failure> {
    let program = program_in(&folder()?);
    if is_right(&program) {
        return Ok(program);
    }
    Err(Failure::failed(format!(
        "there is no emulator of version {} on this computer. Run `auris setup emulator`, which installs it",
        version("QEMU_VERSION")
    )))
}

/// A running chip. It stops when this is dropped.
pub struct Emulator {
    child: Child,
    output: Receiver<Vec<u8>>,
    flash: PathBuf,
    size: usize,
}

impl Emulator {
    pub fn start(program: &Path, image: &Image) -> Result<Self, Failure> {
        let folder = image.folder.join("emulator");
        let failed = |e: std::io::Error| {
            Failure::failed(format!("cannot write in {}: {e}", folder.display()))
        };
        fs::create_dir_all(&folder).map_err(failed)?;
        let size = image.layout.size as usize;
        let mut flash = image.flash.clone();
        flash.resize(size, 0xFF);
        flash.resize(FLASH, PATTERN);
        let flash_file = folder.join("flash");
        fs::write(&flash_file, flash).map_err(failed)?;
        // The emulated chip has empty eFuses and would be revision 0.0. This file makes it 3.1.
        // It has nothing to do with the eFuses of a real chip.
        let mut fuses = [0; 124];
        fuses[12..16].copy_from_slice(&(1u32 << 15).to_le_bytes());
        fuses[20..24].copy_from_slice(&(1u32 << 20 | 1 << 24).to_le_bytes());
        fs::write(folder.join("fuses"), fuses).map_err(failed)?;

        let mut child = Command::new(program)
            // Relative names, because a comma in a path would end it.
            .current_dir(&folder)
            .args(["-machine", "esp32", "-display", "none", "-monitor", "none"])
            // Every instruction takes 4 ns, so a run does not depend on how busy the computer is.
            .args(["-serial", "stdio", "-icount", "shift=2,sleep=off"])
            .args(["-drive", "file=flash,if=mtd,format=raw"])
            .args(["-drive", "file=fuses,if=none,format=raw,id=efuse"])
            .args([
                "-global",
                "driver=nvram.esp32.efuse,property=drive,value=efuse",
            ])
            // Never closed and never written. With an input that has ended, the emulator says nothing.
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(fs::File::create(folder.join("errors")).map_err(failed)?)
            .spawn()
            .map_err(|e| no_start("the emulator", &e))?;
        let mut stdout = child.stdout.take().expect("is piped");
        let (sender, output) = channel();
        thread::spawn(move || {
            let mut bytes = [0; 4096];
            while let Ok(count @ 1..) = stdout.read(&mut bytes) {
                if sender.send(bytes[..count].to_vec()).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            output,
            flash: flash_file,
            size,
        })
    }

    /// Waits a moment for more output. `None` once the emulator has ended.
    pub fn read(&mut self) -> Option<Vec<u8>> {
        match self.output.recv_timeout(Duration::from_millis(10)) {
            Ok(bytes) => Some(bytes),
            Err(RecvTimeoutError::Timeout) => Some(Vec::new()),
            Err(RecvTimeoutError::Disconnected) => None,
        }
    }

    /// What the emulator itself said, for when the chip said nothing.
    pub fn errors(&self) -> String {
        let file = self.flash.with_file_name("errors");
        fs::read_to_string(file)
            .unwrap_or_default()
            .trim()
            .to_owned()
    }

    /// Stops it, and says whether nothing behind the flash layout was written.
    pub fn end(mut self) -> bool {
        self.stop();
        let flash = fs::read(&self.flash).unwrap_or_default();
        flash.len() == FLASH && flash[self.size..].iter().all(|byte| *byte == PATTERN)
    }

    fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Emulator {
    fn drop(&mut self) {
        self.stop();
    }
}
