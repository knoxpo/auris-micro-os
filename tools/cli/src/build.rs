//! `auris build`: compiles the program and the bootloader, and makes the file for flash.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use auris_boot::Slot;
use auris_pack::FlashFile;
use serde_json::Value;

use crate::{
    output::{Failure, array, object, string},
    packages::{self, Espressif, Packages, System},
    project,
    toolchain::Toolchain,
};

/// The largest program for the profile micro. A slot could hold more, but the rest is
/// reserved for growth.
const MAX_PROGRAM: usize = 704 * 1024;
const MAX_BOOTLOADER: usize = 48 * 1024;
const BOOTLOADER: &str = "auris-bootloader-esp32";

/// Returns what to print.
pub fn run(args: &[String], json: bool) -> Result<String, Failure> {
    let locked = parse(args)?;
    let here = env::current_dir()
        .map_err(|e| Failure::failed(format!("cannot open the current folder: {e}")))?;
    let project = project::find(&here)?;
    let toolchain = Toolchain::find()?;

    let metadata = toolchain.metadata(&project.folder, locked)?;
    let packages = Packages::new(&metadata);
    let out = packages.target_folder().join("auris");
    let flash_file = out.join("flash.bin");
    // From here on, a build that fails leaves no older program that could be taken for the new one.
    remove(&flash_file)?;
    fs::create_dir_all(&out)
        .map_err(|e| Failure::failed(format!("cannot create {}: {e}", out.display())))?;
    let system = packages.system()?;
    let root = packages.root()?;
    let name = root["name"].as_str().unwrap_or_default();
    let version = root["version"].as_str().unwrap_or_default();
    let numbers = auris_pack::parse_version(version).map_err(|_| {
        Failure::failed(format!(
            "the version {version} in Cargo.toml does not fit. Use three plain numbers up to 65535, such as 1.2.3"
        ))
    })?;

    let built = toolchain.build(&project.folder, program_of(root)?, |cargo| {
        cargo.args(locked.then_some("--locked"));
    })?;
    let radio = |p: &Value| packages::is_radio_driver(p, &system.folder);
    let espressif = packages.espressif(root, &built.for_chip, radio);
    let own = |p: &Value| packages::is_auris(p, &system.folder);
    let added = packages.espressif(root, &built.for_chip, own);
    check_espressif(&espressif, &added, system.local)?;

    let bootloader = build_bootloader(&toolchain, &system, &out)?;
    let boot = toolchain.save_image(
        &bootloader,
        project.flash_size,
        &out.join("bootloader.bin"),
        // The descriptor is for Espressif's bootloader.
        &["--ignore-app-descriptor"],
    )?;
    check_size("the bootloader", boot.len(), MAX_BOOTLOADER)?;
    let app_file = out.join("app.bin");
    let app = toolchain.save_image(&built.program, project.flash_size, &app_file, &[])?;
    check_size(name, app.len(), MAX_PROGRAM)?;

    let flash = pack(&app_file, &boot, &app, version, numbers)?;
    fs::write(&flash_file, flash)
        .map_err(|e| Failure::failed(format!("cannot write {}: {e}", flash_file.display())))?;

    let mut names: Vec<_> = espressif.iter().map(|e| e.name.as_str()).collect();
    names.dedup();
    if json {
        return Ok(object(&[
            ("ok", "true".into()),
            ("name", string(name)),
            ("version", string(version)),
            ("profile", string(&project.profile)),
            ("target", string(project.target)),
            ("program_bytes", app.len().to_string()),
            ("program_limit", MAX_PROGRAM.to_string()),
            ("bootloader_bytes", boot.len().to_string()),
            ("flash_file", string(&flash_file.display().to_string())),
            ("espressif", array(names.iter().map(|n| string(n)))),
        ]));
    }
    let shown = flash_file.strip_prefix(&here).unwrap_or(&flash_file);
    let mut text = format!(
        "Built {name} {version}\n  profile     {}\n  target      {}\n  program     {} of {} KiB\n  bootloader  {} KiB\n  for flash   {}",
        project.profile,
        project.target,
        app.len().div_ceil(1024),
        MAX_PROGRAM / 1024,
        boot.len().div_ceil(1024),
        shown.display()
    );
    if !names.is_empty() {
        text += &format!(
            "\nnote: the program contains Espressif code: {}. Auris itself still needs it to start the chip. That is allowed only in projects made with --os-path, until Auris has start-up code of its own",
            names.join(", ")
        );
    }
    Ok(text)
}

/// Returns whether --locked is there.
fn parse(args: &[String]) -> Result<bool, Failure> {
    for arg in args {
        if arg != "--locked" {
            return Err(Failure::usage(format!(
                "`build` takes only --locked and --json, but got {arg}. See auris --help"
            )));
        }
    }
    Ok(!args.is_empty())
}

fn remove(file: &Path) -> Result<(), Failure> {
    match fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(Failure::failed(format!(
            "cannot remove the old {}: {e}",
            file.display()
        ))),
        _ => Ok(()),
    }
}

/// The name of the one program in this package.
fn program_of(package: &Value) -> Result<&str, Failure> {
    let targets = package["targets"].as_array().into_iter().flatten();
    let is_program = |t: &&Value| t["kind"].as_array().is_some_and(|k| k[0] == "bin");
    let names: Vec<_> = targets
        .filter(is_program)
        .filter_map(|t| t["name"].as_str())
        .collect();
    match names[..] {
        [name] => Ok(name),
        [] => Err(Failure::failed(
            "the project has no program. Add src/main.rs",
        )),
        _ => Err(Failure::failed(format!(
            "the project has {} programs: {}. A board runs one, so keep one [[bin]] in Cargo.toml",
            names.len(),
            names.join(", ")
        ))),
    }
}

/// `found` is everything outside the radio driver. `added` is the part of it that does not
/// come from Auris itself.
fn check_espressif(found: &[Espressif], added: &[Espressif], local: bool) -> Result<(), Failure> {
    // Auris itself still needs esp-hal. Goes away with roadmap items 0.3 and 1.0, and then
    // everything in `found` is refused.
    let refused = if local { added } else { found };
    if refused.is_empty() {
        return Ok(());
    }
    let list: Vec<_> = refused
        .iter()
        .map(|e| format!("{} (used by {})", e.name, e.used_by))
        .collect();
    Err(Failure::failed(format!(
        "the program contains Espressif packages outside the radio driver: {}. Remove them from the dependencies",
        list.join(", ")
    )))
}

/// Builds the bootloader from the same Auris that the program uses.
fn build_bootloader(
    toolchain: &Toolchain,
    system: &System,
    out: &Path,
) -> Result<PathBuf, Failure> {
    let built = toolchain.build(&system.folder, BOOTLOADER, |cargo| {
        cargo.args(["--locked", "--package", BOOTLOADER, "-Zbuild-std=core"]);
        // Keeps the paths of this computer out.
        cargo.args([
            "-Ztrim-paths",
            "--config",
            "profile.release.trim-paths='all'",
        ]);
        cargo.arg("--target-dir").arg(out.join("bootloader"));
        for (name, _) in env::vars_os() {
            if name.to_str().is_some_and(changes_code) {
                cargo.env_remove(name);
            }
        }
    })?;
    let metadata = toolchain.metadata(&system.folder, true)?;
    let packages = Packages::new(&metadata);
    let root = packages.by_name(BOOTLOADER).unwrap_or(&Value::Null);
    let found = packages.espressif(root, &built.for_chip, |_| false);
    if found.is_empty() {
        return Ok(built.program);
    }
    let names: Vec<_> = found.iter().map(|e| e.name.as_str()).collect();
    Err(Failure::failed(format!(
        "the bootloader contains Espressif packages: {}. This is a fault in Auris, not in your project",
        names.join(", ")
    )))
}

/// Whether Cargo takes compiler flags or optimisation settings from this variable. They are
/// meant for the program. The bootloader has to stay the one of the release.
fn changes_code(variable: &str) -> bool {
    ["RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS"].contains(&variable)
        || ["CARGO_TARGET_XTENSA_ESP32_NONE_ELF_", "CARGO_PROFILE_"]
            .iter()
            .any(|start| variable.starts_with(start))
}

fn check_size(name: &str, size: usize, limit: usize) -> Result<(), Failure> {
    if size <= limit {
        return Ok(());
    }
    Err(Failure::budget(format!(
        "{name} is {} KiB, but the limit is {} KiB. Make it {} bytes smaller",
        size.div_ceil(1024),
        limit / 1024,
        size - limit
    )))
}

/// Puts everything where it belongs in flash, and lets the bootloader's own code choose.
fn pack(
    app_file: &Path,
    boot: &[u8],
    app: &[u8],
    version: &str,
    numbers: [u16; 3],
) -> Result<Vec<u8>, Failure> {
    let failed = |e: Box<dyn std::error::Error>| Failure::failed(e.to_string());
    let record = auris_pack::record(&app_file.display().to_string(), app.to_vec(), version);
    let flash = auris_pack::flash_image(boot, app, &record.map_err(failed)?).map_err(failed)?;
    let choice = FlashFile::padded(flash.clone()).reset().map_err(failed)?;
    let choice = choice.choice;
    if choice.slot != Slot::A || choice.image.version != numbers {
        return Err(Failure::failed(format!(
            "the bootloader would start something else: {choice:?}. This is a fault in Auris"
        )));
    }
    Ok(flash)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn espressif(name: &str, used_by: &str) -> Espressif {
        Espressif {
            name: name.into(),
            used_by: used_by.into(),
        }
    }

    #[test]
    fn only_a_local_auris_may_bring_espressif_code() {
        let found = [espressif("esp-hal", "auris-start-esp32")];
        assert!(check_espressif(&found, &[], true).is_ok());
        assert!(check_espressif(&[], &[], false).is_ok());
        let error = check_espressif(&found, &[], false).unwrap_err();
        let error = format!("{error:?}");
        assert!(error.contains("code: 1") && error.contains("esp-hal (used by auris-start-esp32)"));
        let added = [espressif("esp-println", "device")];
        let error = format!("{:?}", check_espressif(&found, &added, true).unwrap_err());
        assert!(error.contains("esp-println (used by device)") && !error.contains("esp-hal"));
    }

    #[test]
    fn the_limit_is_704_kib() {
        assert!(check_size("device", 720_896, MAX_PROGRAM).is_ok());
        let error = check_size("device", 720_900, MAX_PROGRAM).unwrap_err();
        let error = format!("{error:?}");
        assert!(error.contains("code: 4"), "{error}");
        assert!(
            error.contains("device is 705 KiB, but the limit is 704 KiB. Make it 4 bytes smaller"),
            "{error}"
        );
    }

    #[test]
    fn a_project_has_one_program() {
        let package = |targets: &[(&str, &str)]| {
            let targets: Vec<_> = targets
                .iter()
                .map(|(kind, name)| json!({"kind": [kind], "name": name}))
                .collect();
            json!({ "targets": targets })
        };
        let one = package(&[("lib", "device"), ("bin", "pump"), ("example", "x")]);
        assert_eq!(program_of(&one).unwrap(), "pump");
        for (targets, message) in [
            (package(&[("lib", "device")]), "has no program"),
            (package(&[("bin", "a"), ("bin", "b")]), "2 programs: a, b"),
        ] {
            let error = format!("{:?}", program_of(&targets).unwrap_err());
            assert!(error.contains(message), "{error}");
        }
    }
}
