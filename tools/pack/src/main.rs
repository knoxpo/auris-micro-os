//! Makes the records that the bootloader reads. It only writes files, never a device.
//!
//!     auris-pack record <image.bin> <major.minor.patch> <out.bin>
//!     auris-pack select <a|b> <sequence> <out.bin>
//!     auris-pack check <flash.bin>

use std::{env, error::Error, fs, process::ExitCode};

use auris_boot::{Flash, ImageRecord, Selection, Slot};
use auris_chip_esp32::{
    LAYOUT, TARGET,
    image::{self, HEADER_LEN, Header, SEGMENT_HEADER_LEN},
};
use sha2::{Digest, Sha256};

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
    let bytes = fs::read(path)?;
    if bytes.is_empty() || bytes.len() % 4 != 0 || bytes.len() > LAYOUT.max_image() as usize {
        return Err(format!("{path} is {} bytes, which a slot cannot hold", bytes.len()).into());
    }
    // Slots start on a page boundary, as this file does, so the answer is the same there.
    let length = bytes.len() as u32;
    let mut file = FlashFile(bytes);
    if !image::loadable(&mut file, 0, length)? {
        return Err(format!("{path} is not a program that the ESP32 bootloader can load").into());
    }
    let bytes = file.0;
    let parts = version
        .split('.')
        .map(str::parse)
        .collect::<Result<Vec<u16>, _>>()?;
    let record = ImageRecord {
        target: TARGET,
        length: bytes.len() as u32,
        version: parts.try_into().map_err(|_| "a version has three parts")?,
        sha256: Sha256::digest(&bytes).into(),
    };
    Ok(fs::write(out, record.to_bytes())?)
}

fn select(slot: &str, sequence: &str, out: &str) -> Result<(), Box<dyn Error>> {
    let slot = match slot {
        "a" => Slot::A,
        "b" => Slot::B,
        _ => return Err("the slot is a or b".into()),
    };
    Ok(fs::write(
        out,
        Selection::new(sequence.parse()?, slot).to_bytes(),
    )?)
}

/// A flash image in memory, so `check` can run the bootloader's own code on it.
struct FlashFile(Vec<u8>);

impl Flash for FlashFile {
    type Error = std::convert::Infallible;
    fn loadable(&mut self, offset: u32, length: u32) -> Result<bool, Self::Error> {
        image::loadable(self, offset, length)
    }
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), Self::Error> {
        buf.copy_from_slice(&self.0[offset as usize..][..buf.len()]);
        Ok(())
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), Self::Error> {
        for (old, new) in self.0[offset as usize..].iter_mut().zip(data) {
            *old &= new;
        }
        Ok(())
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), Self::Error> {
        self.0[offset as usize..][..LAYOUT.sector_size as usize].fill(0xFF);
        Ok(())
    }
}

/// Shows what the bootloader would start on the next three resets if nothing confirms,
/// and how it would load it. The file itself is not changed.
fn check(path: &str) -> Result<(), Box<dyn Error>> {
    let mut flash = FlashFile(fs::read(path)?);
    let end = LAYOUT.slot(Slot::B) + LAYOUT.slot_size;
    if flash.0.len() < end as usize {
        return Err(format!("{path} ends before the last slot, at {end:#x}").into());
    }
    for reset in 1..=3 {
        let choice =
            auris_boot::choose(&mut flash, &LAYOUT).map_err(|e| format!("reset {reset}: {e:?}"))?;
        println!(
            "reset {reset}: slot {:?}, version {:?}, {:?}",
            choice.slot, choice.image.version, choice.reason
        );
        let slot = LAYOUT.slot(choice.slot);
        let mut bytes = [0; HEADER_LEN as usize];
        flash.read(slot, &mut bytes)?;
        let header = Header::parse(&bytes).map_err(|e| format!("{e:?}"))?;
        let mut at = HEADER_LEN;
        for _ in 0..header.segments {
            let mut bytes = [0; SEGMENT_HEADER_LEN as usize];
            flash.read(slot + at, &mut bytes)?;
            let (load, next) =
                image::plan(&bytes, slot, at, choice.image.length).map_err(|e| format!("{e:?}"))?;
            println!("  {load:x?}");
            at = next;
        }
        println!("  entry {:#x}", header.entry);
    }
    Ok(())
}
