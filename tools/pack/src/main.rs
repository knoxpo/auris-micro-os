//! Makes the records and images that the bootloader reads. It only writes files, never a device.
//! `<layout>` is nano, lite-1m, lite-512k or micro. Nano has no slot B, so `slot`
//! refuses it.
//!
//!     auris-pack record <layout> <image.bin> <major.minor.patch> <out.bin>
//!     auris-pack select <a|b> <sequence> <out.bin>
//!     auris-pack flash <layout> <bootloader.bin> <program.bin> <major.minor.patch> <out.img>
//!     auris-pack slot <layout> <a|b> <program.bin> <major.minor.patch> <out.img>
//!     auris-pack sign <layout> <key.pem> <program.bin> <major.minor.patch> <out.bin>
//!     auris-pack sign-bootloader <layout> <key.pem> <bootloader.bin> <out.bin>
//!     auris-pack start-key <key.pem>
//!     auris-pack seal <program> <out>
//!     auris-pack log <program> <program.bin> <folder>
//!     auris-pack show <layout>
//!     auris-pack check <layout> <flash.bin>
//!
//! `flash` makes flash from its start to the end of slot A, and `slot` the whole of one slot.
//! `sign` makes a program for signed start, which then goes into `flash` and `slot`. `start-key`
//! prints what a bootloader is built with. `sign-bootloader` is for the emulator.
//! `seal` prints which file an image has to be made of. For a program with a log, that is `<out>`, a copy with
//! the hash of the texts in it. `log` takes the texts of log messages from the compiled program, into a file for `auris monitor`.
//! `show` prints what scripts need, one name and number per line.

use std::{env, error::Error, fs, path::Path, process::ExitCode};

use auris_boot::Slot;
use auris_chip_esp32::image;
use auris_pack::{
    FlashFile, FlashLayout, layout,
    log::{self, Texts},
    signing::Key,
};

const USAGE: &str = "\
usage: auris-pack record <layout> <image.bin> <major.minor.patch> <out.bin>
       auris-pack select <a|b> <sequence> <out.bin>
       auris-pack flash <layout> <bootloader.bin> <program.bin> <major.minor.patch> <out.img>
       auris-pack slot <layout> <a|b> <program.bin> <major.minor.patch> <out.img>
       auris-pack sign <layout> <key.pem> <program.bin> <major.minor.patch> <out.bin>
       auris-pack sign-bootloader <layout> <key.pem> <bootloader.bin> <out.bin>
       auris-pack start-key <key.pem>
       auris-pack seal <program> <out>
       auris-pack log <program> <program.bin> <folder>
       auris-pack show <layout>
       auris-pack check <layout> <flash.bin>";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        ["record", layout, image, version, out] => record(layout, image, version, out),
        ["select", slot, sequence, out] => select(slot, sequence, out),
        ["flash", layout, boot, program, version, out] => {
            flash(layout, boot, program, version, out)
        }
        ["slot", layout, slot, program, version, out] => {
            self::slot(layout, slot, program, version, out)
        }
        ["sign", layout, key, program, version, out] => sign(layout, key, program, version, out),
        ["sign-bootloader", layout, key, boot, out] => sign_bootloader(layout, key, boot, out),
        ["start-key", key] => start_key(key),
        ["seal", program, out] => seal(program, out),
        ["log", program, image, folder] => texts(program, image, folder),
        ["show", layout] => show(layout),
        ["check", layout, flash] => check(layout, flash),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("auris-pack: {e}");
            ExitCode::from(1)
        }
    }
}

fn named(name: &str) -> Result<&'static FlashLayout, Box<dyn Error>> {
    Ok(FlashLayout::named(name).ok_or_else(|| {
        let names = layout::ALL.map(|layout| layout.name);
        format!(
            "there is no layout {name}. The layouts are {}",
            names.join(", ")
        )
    })?)
}

fn record(layout: &str, path: &str, version: &str, out: &str) -> Result<(), Box<dyn Error>> {
    let record = auris_pack::record(named(layout)?, path, fs::read(path)?, version)?;
    Ok(fs::write(out, record)?)
}

fn select(slot: &str, sequence: &str, out: &str) -> Result<(), Box<dyn Error>> {
    Ok(fs::write(out, auris_pack::select(slot, sequence)?)?)
}

fn flash(
    layout: &str,
    boot: &str,
    path: &str,
    version: &str,
    out: &str,
) -> Result<(), Box<dyn Error>> {
    let (layout, program) = (named(layout)?, fs::read(path)?);
    let record = auris_pack::record(layout, path, program.clone(), version)?;
    let flash = auris_pack::flash_image(layout, &fs::read(boot)?, &program, &record)?;
    Ok(fs::write(out, flash)?)
}

fn slot(
    layout: &str,
    slot: &str,
    path: &str,
    version: &str,
    out: &str,
) -> Result<(), Box<dyn Error>> {
    let (layout, program) = (named(layout)?, fs::read(path)?);
    let slot = match slot {
        "a" => Slot::A,
        "b" => Slot::B,
        _ => return Err("the slot is a or b".into()),
    };
    if !layout.boot.slots().contains(&slot) {
        return Err(format!("the layout {} has only slot A", layout.name).into());
    }
    let record = auris_pack::record(layout, path, program.clone(), version)?;
    let flash = auris_pack::slot_image(layout, slot, &program, &record)?;
    Ok(fs::write(out, flash)?)
}

fn sign(
    layout: &str,
    key: &str,
    path: &str,
    version: &str,
    out: &str,
) -> Result<(), Box<dyn Error>> {
    let key = Key::read(Path::new(key))?;
    let program = key.sign_program(named(layout)?, path, &fs::read(path)?, version)?;
    Ok(fs::write(out, program)?)
}

fn sign_bootloader(layout: &str, key: &str, boot: &str, out: &str) -> Result<(), Box<dyn Error>> {
    let key = Key::read(Path::new(key))?;
    let signed = key.sign_bootloader(named(layout)?, &fs::read(boot)?)?;
    Ok(fs::write(out, signed)?)
}

fn start_key(key: &str) -> Result<(), Box<dyn Error>> {
    let id = Key::read(Path::new(key))?.id();
    let id: String = id.iter().map(|b| format!("{b:02x}")).collect();
    println!("{id}");
    Ok(())
}

fn seal(program: &str, out: &str) -> Result<(), Box<dyn Error>> {
    match log::seal(&fs::read(program)?)? {
        Some(sealed) => {
            fs::write(out, sealed)?;
            println!("{out}");
        }
        None => println!("{program}"),
    }
    Ok(())
}

/// Prints the name of the file.
fn texts(program: &str, image: &str, folder: &str) -> Result<(), Box<dyn Error>> {
    let texts = Texts::of_program(&fs::read(program)?, &fs::read(image)?)?;
    let texts = texts.ok_or_else(|| format!("{program} has no log messages"))?;
    let file = Path::new(folder).join(texts.file_name());
    fs::write(&file, texts.to_file())?;
    println!("{}", file.display());
    Ok(())
}

fn show(layout: &str) -> Result<(), Box<dyn Error>> {
    let layout = named(layout)?;
    println!("size {}", layout.size);
    println!("visible {}", layout.visible);
    println!("header_kib {}", auris_pack::header_kib(layout, 4096));
    println!("program_limit {}", layout.program_limit);
    println!("slot_a {:#x}", layout.boot.slot_a);
    if let Some(b) = layout.boot.slot_b {
        println!("slot_choice {:#x}", b.selection[0]);
        println!("slot_b {:#x}", b.start);
    }
    println!("settings {:#x}", layout.settings.start);
    println!("settings_size {}", layout.settings.size());
    println!("crash_records {:#x}", layout.crash_and_logs.start);
    println!("crash_records_size {}", layout.crash_and_logs.size());
    Ok(())
}

/// Shows the number of the bootloader, what it would start on the next three resets if nothing confirms,
/// and how it would load it. The file itself is not changed.
fn check(layout: &str, path: &str) -> Result<(), Box<dyn Error>> {
    let mut flash = FlashFile::new(named(layout)?, path, fs::read(path)?)?;
    println!(
        "bootloader number {}",
        image::bootloader_number(&mut flash)?
    );
    for reset in 1..=3 {
        let start = flash.reset().map_err(|e| format!("reset {reset}: {e}"))?;
        let choice = start.choice;
        println!(
            "reset {reset}: slot {:?}, version {:?}, {:?}",
            choice.slot, choice.image.version, choice.reason
        );
        for load in start.loads {
            println!("  {load:x?}");
        }
        println!("  entry {:#x}", start.entry);
    }
    Ok(())
}
