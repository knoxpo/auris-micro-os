//! `auris ota`: makes the keys, signs a release, and brings it to a device over the cable.

pub mod key;
mod link;
mod release;

use std::{fs, path::PathBuf, time::Instant};

use auris_ota::{Boards, MAX_MANIFEST, Manifest, epoch::Epoch};
use auris_ota_link::State;
use auris_pack::signing;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{
    build::{self, Wanted},
    commands::Options,
    monitor,
    output::{Failure, object, print_error, string},
    port, project, release_shell, serial, start_key,
    toolchain::with_gcc,
    ui,
};
use key::PrivateKey;
use link::Link;
use release::Release;

/// The version of the settings that Auris writes. No device compares it yet.
const SETTINGS: u32 = 1;
/// The place of each part in flash. A device refuses another number.
const FLASH_LAYOUT: u32 = 1;

/// `auris ota key`
pub fn key(options: &Options, json: bool) -> Result<String, Failure> {
    let here = project::here()?;
    let folder = project::folder(&here);
    let name = match (&options.word, folder) {
        (Some(name), _) => name.clone(),
        (None, Some(folder)) => project::name(folder),
        (None, None) => {
            return Err(Failure::usage(
                "a name for the key is missing, such as `auris ota key lamp`. In a project it is the name of that",
            ));
        }
    };
    key::check_name(&name)?;
    let private = match options.value("--file") {
        Some(file) => PathBuf::from(file),
        None => key::default_file(&name)?,
    };
    let public = folder.unwrap_or(&here).join(format!("{name}.pub"));
    let again = options.has("--public");
    let key = if again {
        if options.has("--id") {
            return Err(Failure::usage(
                "--id is only for a new key. This one has its ID",
            ));
        }
        PrivateKey::read(&private)?
    } else {
        // Before anything is made.
        key::check_new(&public)?;
        PrivateKey::create(&private, number(options, "--id")?.unwrap_or(1))?
    };
    key::write_public(&public, &key.public())?;

    let shown = public.strip_prefix(&here).unwrap_or(&public).display();
    if json {
        return Ok(object(&[
            ("ok", "true".into()),
            ("id", key.id.to_string()),
            ("private_key", string(&private.display().to_string())),
            ("public_key", string(&public.display().to_string())),
        ]));
    }
    let first = if again {
        format!("Wrote the public half of key {} once more", key.id)
    } else {
        format!("Made key {} for {name}", key.id)
    };
    let text = format!(
        "{first}\n  private  {}\n  public   {shown}",
        private.display()
    );
    let (id, result) = (key.id, ui::result(&text));
    Ok(format!(
        "{result}\n\nThe private key is not encrypted. Keep a copy in a safe place, and never put it into Git.\n\nThe public key belongs into one of two lists of the program, and never into both:\n  update::Product  ({id}, *include_bytes!(\"../{name}.pub\")),\n  shell::Access    ({id}, include_bytes!(\"../{name}.pub\")),\n\nIn the first, whoever has the private key can replace the program on your devices. In the second,\nthey can run the commands of a release, with `auris shell`."
    ))
}

/// `auris ota sign`
pub fn sign(options: &Options, json: bool) -> Result<String, Failure> {
    let here = project::here()?;
    let file = options.value("--file").map(PathBuf::from);
    if file.is_some() && (options.has("--no-build") || options.has("--locked")) {
        return Err(Failure::usage(
            "--file is a finished build, so it does not go together with --no-build and --locked",
        ));
    }
    let project = match &file {
        Some(_) => project::folder(&here).map(project::name),
        None => Some(project::name(project::need_folder(&here)?)),
    };
    let product = options.value("--product").map(str::to_owned).or(project);
    let product = product.ok_or_else(|| {
        Failure::usage("--product is missing. Give the name that the program has for itself")
    })?;
    let boards = boards(options.value("--boards").unwrap_or("1"))?;
    let given_epoch = number(options, "--epoch")?;
    let sequence = number(options, "--sequence")?.unwrap_or(0);
    // Before the build, which takes longer than finding out that there is no key.
    let key = PrivateKey::read(&match options.value("--key") {
        Some(file) => PathBuf::from(file),
        None => {
            key::check_name(&product)?;
            key::default_file(&product)?
        }
    })?;

    let (flash, folder, tools) = match file {
        Some(file) => {
            let flash = fs::read(&file)
                .map_err(|e| Failure::failed(format!("cannot read {}: {e}", file.display())))?;
            let folder = file.parent().map(PathBuf::from).unwrap_or_default();
            if !json {
                print_error(
                    "Nobody knows which tools made this file, so the release does not say it",
                );
            }
            (flash, folder, "null".to_owned())
        }
        None => {
            let locked = options.has("--locked");
            let image = if options.has("--no-build") {
                build::existing(locked, true)?
            } else {
                build::build(Wanted {
                    locked,
                    release: true,
                    ..Wanted::default()
                })?
                .0
            };
            (image.flash, image.folder, image.tools)
        }
    };
    let (layout, record, image) = release::image_in(&flash)?;
    // Every release for an update goes through here, whichever command built the program. No option allows an
    // open shell, or the time from anybody.
    let shell = auris_shell::kind_in_image(image);
    release_shell::check(shell, None)?;
    if auris_clock::is_in_image(image) {
        return Err(Failure::failed(
            "this program takes the time from whoever has the cable, so it cannot be a release. Build it without the thread that calls `clock::over_cable`",
        ));
    }
    let epoch = epoch(given_epoch, image)?;
    let build: String = record.sha256[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let manifest = Manifest {
        product: &product,
        boards,
        target: record.target,
        size: record.length,
        sha256: record.sha256,
        version: record.version,
        epoch,
        // No program needs a newer one so far.
        oldest_bootloader: 0,
        settings: SETTINGS,
        flash_layout: FLASH_LAYOUT,
        release: sequence,
        build: &build,
        key: key.id,
    };
    let mut buffer = [0; MAX_MANIFEST];
    let bytes = manifest.encode(&mut buffer).ok_or_else(|| {
        Failure::usage(format!(
            "the product {product:?} does not fit. Use 1 to 32 visible ASCII characters"
        ))
    })?;
    let release = Release {
        signature: key.sign(bytes),
        manifest: bytes,
        image,
    };
    let version = release::version(record.version);
    let out = match options.value("--out") {
        Some(out) => PathBuf::from(out),
        None => folder.join(format!("{product}-{version}.ota")),
    };
    release::write(&out, &release)?;
    let bytes = fs::read(&out)
        .map_err(|e| Failure::failed(format!("cannot read {}: {e}", out.display())))?;
    let digest = Sha256::digest(&bytes);
    let digest: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    // Beside the release, whose format every device knows.
    let about = out.with_file_name(format!(
        "{}.tools.json",
        out.file_stem().unwrap_or_default().to_string_lossy()
    ));
    let text = object(&[
        ("schema", "1".into()),
        ("product", string(&product)),
        ("version", string(&version)),
        ("sha256", string(&digest)),
        ("tools", tools.clone()),
    ]);
    build::write(&about, format!("{text}\n").as_bytes())?;
    let start = signing::signed_by(image).map(|id| start_key::short(&id));
    if json {
        return Ok(object(&[
            ("ok", "true".into()),
            ("file", string(&out.display().to_string())),
            ("product", string(&product)),
            ("version", string(&version)),
            ("layout", string(layout.name)),
            ("key", key.id.to_string()),
            ("epoch", epoch.to_string()),
            ("build", string(&build)),
            ("image_bytes", image.len().to_string()),
            ("shell", string(release_shell::word(shell))),
            (
                "start_key",
                start.as_ref().map_or("null".into(), |id| string(id)),
            ),
            ("tools", tools),
            ("tools_file", string(&about.display().to_string())),
        ]));
    }
    let boards: Vec<_> = manifest
        .boards
        .as_slice()
        .iter()
        .map(u16::to_string)
        .collect();
    let shown = out.strip_prefix(&here).unwrap_or(&out).display();
    Ok(ui::result(&format!(
        "Signed {product} {version} with key {}\n  for      {}, board revision {}\n  image    {} KiB, build {build}\n  epoch    {epoch}\n  release  {shown}{}{}{}",
        key.id,
        layout.name,
        boards.join(", "),
        image.len().div_ceil(1024),
        start.map_or(String::new(), |id| format!(
            "\n  start    also signed with start key {id}"
        )),
        release_shell::text(shell).map_or(String::new(), |text| format!("\n  shell    {text}")),
        made_with(&tools),
    )))
}

/// A line for each tool that made the program.
fn made_with(tools: &str) -> String {
    let tools: Value = serde_json::from_str(tools).unwrap_or_default();
    let lines = tools.as_array().into_iter().flatten().map(|tool| {
        let text = |key: &str| tool[key].as_str();
        let version = with_gcc(text("version").unwrap_or("unknown"), text("gcc"));
        let who = match (tool["override"] == true, text("given_as")) {
            (true, Some("path")) => ", another one, chosen by its path",
            (true, Some("name")) => ", another one, chosen by its name in rustup",
            (true, _) => ", in place of the usual one",
            (false, _) => "",
        };
        format!(
            "\n  tool     {} {version}{who}",
            text("name").unwrap_or("unknown")
        )
    });
    lines.collect()
}

/// `auris ota install`
pub fn install(options: &Options, json: bool) -> Result<String, Failure> {
    let file = options.word.as_ref().map(PathBuf::from).ok_or_else(|| {
        Failure::usage(
            "the release is missing, such as `auris ota install lamp-1.2.0.ota`. `auris ota sign` makes it",
        )
    })?;
    let bytes = fs::read(&file)
        .map_err(|e| Failure::failed(format!("cannot read {}: {e}", file.display())))?;
    let release = Release::read(&bytes).map_err(|problem| {
        Failure::failed(format!(
            "{} {problem}. Make it again with `auris ota sign`",
            file.display()
        ))
    })?;
    // `read` has checked it.
    let manifest = Manifest::decode(release.manifest).expect("it was read before");
    let version = release::version(manifest.version);

    let port = match options.value("--port") {
        None => port::ask()?,
        port => port::choose(port)?,
    };
    port::check_free(&port)?;
    serial::on_ctrl_c(&monitor::STOP);
    let begin = Instant::now();
    ui::step(1, 3, "asking the device");
    let mut link = Link::open(&port)?;
    let before = link.first_status()?;
    if before.product != manifest.product {
        return Err(Failure::failed(format!(
            "the device on {} is {}, but this release is for {}",
            port.display(),
            before.product,
            manifest.product
        )));
    }
    let old = release::version(before.version);
    // The last try may have been stopped right before its end.
    let is_there = before.version == manifest.version && before.state == State::OnTrial;
    let mut from = 0;
    if !is_there {
        ui::step(
            2,
            3,
            &format!("sending {version} to {}, which runs {old}", before.product),
        );
        from = link.send(&release, &old)?;
        ui::took("Sent", begin.elapsed());
    }
    ui::step(3, 3, "the restart, and the trial of the new version");
    link.result(manifest.version)?;

    if json {
        return Ok(object(&[
            ("ok", "true".into()),
            ("port", string(&port.display().to_string())),
            ("product", string(manifest.product)),
            ("version", string(&version)),
            ("version_before", string(&old)),
            ("continued_at", from.to_string()),
            ("image_bytes", manifest.size.to_string()),
        ]));
    }
    let before = if is_there {
        "it was there already, and has proved itself now".into()
    } else {
        format!("in place of {old}, in {}", ui::duration(begin.elapsed()))
    };
    Ok(ui::result(&format!(
        "Installed {} {version} on {}\n  {before}",
        manifest.product,
        port.display()
    )))
}

/// The one in the program, because that is what a device keeps once the version is confirmed.
fn epoch(given: Option<u32>, image: &[u8]) -> Result<u32, Failure> {
    let own = Epoch::in_image(image).map_err(|_| {
        Failure::failed("the program names more than one security epoch. Use one `update::Product`")
    })?;
    match (given, own) {
        (Some(given), Some(own)) if given != own => Err(Failure::usage(format!(
            "--epoch {given} does not fit, because the program has the epoch {own}. Change it there, in its `update::Product`"
        ))),
        // Each device would install it, and then take no update over the cable any more.
        (None, None) => Err(Failure::failed(
            "this program takes no updates over the cable, so a device that installs it could not be updated that way again. It needs the feature `update` of `auris`, and a thread that calls `update::over_cable`. If you mean it, or if the program takes updates in its own way, give its security epoch, such as --epoch 0",
        )),
        (_, Some(epoch)) | (Some(epoch), None) => Ok(epoch),
    }
}

fn number(options: &Options, name: &str) -> Result<Option<u32>, Failure> {
    let read = |value: &str| {
        value.parse().map_err(|_| {
            Failure::usage(format!(
                "{name} {value} is not a number from 0 to {}",
                u32::MAX
            ))
        })
    };
    options.value(name).map(read).transpose()
}

fn boards(list: &str) -> Result<Boards, Failure> {
    let numbers: Result<Vec<u16>, _> = list.split(',').map(str::parse::<u16>).collect();
    let boards = numbers.ok().and_then(|numbers| Boards::new(&numbers));
    boards.ok_or_else(|| {
        Failure::usage(format!(
            "--boards {list} does not fit. Give up to 8 board revisions, the lowest first, such as 1,2"
        ))
    })
}
