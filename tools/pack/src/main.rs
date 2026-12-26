//! Makes the records that the bootloader reads. It only writes files, never a device.
//!
//!     auris-pack record <image.bin> <major.minor.patch> <out.bin>
//!     auris-pack select <a|b> <sequence> <out.bin>
//!     auris-pack check <flash.bin>

use std::{env, error::Error, fs, process::ExitCode};

use auris_pack::FlashFile;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        ["record", image, version, out] => record(image, version, out),
        ["select", slot, sequence, out] => select(slot, sequence, out),
        ["check", flash] => check(flash),
        _ => {
            eprintln!("usage: auris-pack record <image.bin> <major.minor.patch> <out.bin>");
            eprintln!("       auris-pack select <a|b> <sequence> <out.bin>");
            eprintln!("       auris-pack check <flash.bin>");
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

fn record(path: &str, version: &str, out: &str) -> Result<(), Box<dyn Error>> {
    let record = auris_pack::record(path, fs::read(path)?, version)?;
    Ok(fs::write(out, record)?)
}

fn select(slot: &str, sequence: &str, out: &str) -> Result<(), Box<dyn Error>> {
    Ok(fs::write(out, auris_pack::select(slot, sequence)?)?)
}

/// Shows what the bootloader would start on the next three resets if nothing confirms,
/// and how it would load it. The file itself is not changed.
fn check(path: &str) -> Result<(), Box<dyn Error>> {
    let mut flash = FlashFile::new(path, fs::read(path)?)?;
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
