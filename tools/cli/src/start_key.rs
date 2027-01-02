//! `auris start-key`, and the key that signs programs for signed start. The page
//! apps/docs/content/docs/ota/signed-start.md says what that is. The `openssl` of this computer does the cryptography, through `auris_pack::signing`.

use std::{fs, path::PathBuf};

use auris_pack::signing::{self, Key};

use crate::{
    commands::Options,
    ota::key as files,
    output::{Failure, object, string},
    project, toolchain, ui,
};

/// `auris start-key`
pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let here = project::here()?;
    let name = match (&options.word, project::folder(&here)) {
        (Some(name), _) => name.clone(),
        (None, Some(folder)) => project::name(folder),
        (None, None) => {
            return Err(Failure::usage(
                "a name for the key is missing, such as `auris start-key lamp`. In a project it is the name of that",
            ));
        }
    };
    files::check_name(&name)?;
    let file = file(&name)?;
    let new = files::create(&file, "the private key")?;
    let key = signing::new_key(new).and_then(|()| Key::read(&file));
    let key = key.map_err(|e| {
        // It is ours, and holds no whole key.
        let _ = fs::remove_file(&file);
        Failure::failed(format!("cannot make the key: {e}"))
    })?;
    if json {
        return Ok(object(&[
            ("ok", "true".into()),
            ("start_key", string(&short(&key.id()))),
            ("private_key", string(&file.display().to_string())),
        ]));
    }
    let text = format!(
        "Made start key {} for {name}\n  private  {}",
        short(&key.id()),
        file.display()
    );
    Ok(format!(
        "{}\n\nFrom now on, every build of {name} on this computer is signed with it. Nothing changes on a board\nuntil `auris flash --signed-start on`.\nThe key is not encrypted. Whoever has that file can sign programs for your devices. Without it, a\ndevice with signed start on takes no new program until signed start is off. Keep a copy in a safe\nplace, and never put it into Git.",
        ui::result(&text)
    ))
}

fn file(name: &str) -> Result<PathBuf, Failure> {
    let keys = toolchain::auris_home()?.join("keys");
    Ok(keys.join(format!("{name}.start.pem")))
}

/// Whether this computer has a key for the project with this name. It may be one that cannot be used.
pub fn exists(name: &str) -> bool {
    files::check_name(name).is_ok() && file(name).is_ok_and(|file| file.exists())
}

/// The key for the project with this name, if this computer has one.
pub fn of(name: &str) -> Result<Option<Key>, Failure> {
    if !exists(name) {
        return Ok(None);
    }
    let file = file(name)?;
    files::check_rights_of(&file)?;
    let cannot = |e| {
        Failure::failed(format!(
            "cannot use the start key {}: {e}. Repair it, or move it away to build without a signature",
            file.display()
        ))
    };
    Key::read(&file).map(Some).map_err(cannot)
}

/// How people see a key, also on the serial line of the bootloader.
pub fn short(id: &[u8; 32]) -> String {
    id[..4].iter().map(|b| format!("{b:02x}")).collect()
}
