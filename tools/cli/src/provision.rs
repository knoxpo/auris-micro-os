//! `auris provision`: gives a device its ID and the record of its label code, and writes the file for the label.
//!
//! The code is in that file and nowhere else: not on the screen, not in an error, and not in the arguments of another
//! program. The record is as secret, because somebody who has it can try codes without the device. So what goes to the board and comes
//! back is only in files that other people cannot read, and those are gone at the end.
//!
//! shortcut: Ctrl-C leaves the folder with those files behind, still only for its owner. Catch it before a factory uses this.

mod label_record;
mod scrypt;

use std::{
    env,
    ffi::OsStr,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use auris_pairing::{DeviceId, FACTORY_DATA, LabelCode, factory_data, from_factory_data};
use zeroize::Zeroizing;

use crate::{
    board, build,
    commands::Options,
    lock,
    ota::key as files,
    output::{Failure, object, string},
    port, project, toolchain, ui,
};

/// Returns what to print.
pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    if cfg!(windows) {
        return Err(Failure::failed(
            "`auris provision` does not work on Windows yet, because it cannot keep the label file from other people there. Use macOS or Linux",
        ));
    }
    let project = project::find(&project::here()?)?;
    let name = project::name(&project.folder);
    let layout = build::layout_of(&project);
    let port = match options.value("--port") {
        None => port::ask()?,
        port => port::choose(port)?,
    };
    let _held = lock::take(&port, "auris provision")?;
    port::check_free(&port)?;
    let work = Folder::new()?;

    let region = layout.factory_data;
    let part = region.start..region.end;
    let there = board::read_through(&work.0, &port, part, "Reading the factory data")?;
    let there = Zeroizing::new(there);
    let is_used = there.iter().any(|&byte| byte != 0xFF);
    if is_used && !options.has("--replace") {
        let what = match identity(&there, layout.boot.sector_size) {
            Some(device) => format!("has the identity {} already", short(&device)),
            None => "has factory data that this command cannot read".into(),
        };
        return Err(Failure::failed(format!(
            "the board on {} {what}. Nothing was written. `auris provision --replace` gives it a new identity and a new code, and its printed label is worthless then",
            port.display()
        )));
    }

    let (device, code, copy) = {
        let _busy = ui::Busy::new("Making the identity");
        make()?
    };
    let label = match options.value("--label") {
        Some(file) => PathBuf::from(file),
        None => {
            let file = format!("{name}-{}.txt", short(&device));
            toolchain::auris_home()?.join("labels").join(file)
        }
    };
    // First the label, then the device. Otherwise there can be a device whose code nobody knows.
    write_label(&label, &device, &code)?;
    write_device(&work.0, &port, layout, &copy).map_err(|failure| {
        failure.with_hint(&format!(
            "The board may have a part of its new identity. Run `auris provision --replace`, and delete {} once that has worked: it is the label of this try",
            label.display()
        ))
    })?;

    if json {
        return Ok(object(&[
            ("ok", "true".into()),
            ("name", string(&name)),
            ("port", string(&port.display().to_string())),
            ("device", string(&short(&device))),
            ("label_file", string(&label.display().to_string())),
            ("replaced", is_used.to_string()),
        ]));
    }
    let text = format!(
        "Gave the board on {} the identity {}\n  label  {}",
        port.display(),
        short(&device),
        label.display()
    );
    Ok(format!(
        "{}\n\nThat file has the code for the label. Whoever reads it can pretend to be this device, so never put it\ninto Git. The device cannot show the code again.\nNo outside expert has reviewed the pairing yet. Use this for tests, and sell no device with such a label.",
        ui::result(&text)
    ))
}

type Copy = Zeroizing<[u8; FACTORY_DATA]>;

/// Random numbers of their own for the ID, the code and the salt. They say nothing about each other.
fn make() -> Result<(DeviceId, LabelCode, Copy), Failure> {
    let broken = || Failure::failed("this computer gives only zeros as random numbers");
    let (mut id, mut code) = ([0; 16], Zeroizing::new([0; 5]));
    files::random(&mut id)?;
    files::random(&mut *code)?;
    let id = DeviceId::from_random(id).ok_or_else(broken)?;
    let code = LabelCode::from_random(*code).ok_or_else(broken)?;
    loop {
        let mut salt = [0; 16];
        files::random(&mut salt)?;
        if let Some(record) = label_record::from_code(&code, label_record::COST, &salt) {
            let copy = Zeroizing::new(factory_data(id, &record));
            return Ok((id, code, copy));
        }
    }
}

/// How people see a device. The whole ID is only in the label file.
fn short(device: &DeviceId) -> String {
    device.bytes()[..4]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The first good copy, as the device reads it.
fn identity(bytes: &[u8], sector_size: u32) -> Option<DeviceId> {
    let copies = bytes.chunks(sector_size as usize).take(2);
    let copies = copies.filter_map(|sector| sector.first_chunk());
    copies
        .filter_map(from_factory_data)
        .map(|(device, _)| device)
        .next()
}

fn write_label(file: &Path, device: &DeviceId, code: &LabelCode) -> Result<(), Failure> {
    let (text, qr) = (Zeroizing::new(code.text()), Zeroizing::new(code.qr()));
    let id: String = device.bytes().iter().map(|b| format!("{b:02x}")).collect();
    let first = format!("auris label 1\ndevice {id}\ncode ");
    let mut new = files::create(file, "the label code")?;
    [first.as_bytes(), &*text, b"\nqr ", &*qr, b"\n"]
        .iter()
        .try_for_each(|part| new.write_all(part))
        .and_then(|()| new.sync_all())
        .map_err(|e| {
            // It is ours, and holds half a label.
            let _ = fs::remove_file(file);
            Failure::failed(format!("cannot write {}: {e}", file.display()))
        })
}

/// Writes both copies, reads them back, and restarts the board.
fn write_device(
    folder: &Path,
    port: &Path,
    layout: &auris_pack::FlashLayout,
    copy: &Copy,
) -> Result<(), Failure> {
    let sector = layout.boot.sector_size as usize;
    let mut both = Zeroizing::new(vec![0xFF; 2 * sector]);
    for to in both.chunks_mut(sector) {
        to[..FACTORY_DATA].copy_from_slice(&copy[..]);
    }
    let file = folder.join("factory-data.bin");
    build::write(&file, &both)?;
    let start = layout.factory_data.start;
    let at = format!("{start:#x}");
    board::run(
        port,
        "no-reset",
        &[OsStr::new("write-bin"), OsStr::new(&at), file.as_os_str()],
        "Writing the identity",
        |problem| {
            format!(
                "cannot write to the board on {}: {problem}. Check the cable, and hold the board's BOOT button if it has one",
                port.display()
            )
        },
    )?;
    let part = start..start + both.len() as u32;
    let there = Zeroizing::new(board::read_through(folder, port, part, "Comparing")?);
    if *there != *both {
        return Err(Failure::failed(format!(
            "the board on {} does not have what was written",
            port.display()
        )));
    }
    Ok(())
}

/// A new folder that only its owner can open. It goes with everything in it.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Result<Self, Failure> {
        let mut random = [0; 8];
        files::random(&mut random)?;
        let name = format!("auris-provision-{:016x}", u64::from_le_bytes(random));
        let folder = env::temp_dir().join(name);
        files::create_private_folder(&folder)
            .map_err(|e| Failure::failed(format!("cannot create {}: {e}", folder.display())))?;
        Ok(Self(folder))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is on the label opens what is in the device. The code comes back through the file, as a person reads it.
    #[test]
    fn the_label_and_the_record_belong_together() {
        let (device, code, copy) = make().unwrap();
        let folder = Folder::new().unwrap();
        let file = folder.0.join("label.txt");
        write_label(&file, &device, &code).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        let shown = text.lines().find_map(|line| line.strip_prefix("code "));
        let shown = label_record::tests::code(shown.unwrap().replace('-', "").as_bytes());
        let (found, record) = from_factory_data(&copy).unwrap();
        assert_eq!(found, device);
        let salt = record[4..20].try_into().unwrap();
        let again = label_record::from_code(&shown, label_record::COST, salt).unwrap();
        assert!(*again == *record);
    }
}
