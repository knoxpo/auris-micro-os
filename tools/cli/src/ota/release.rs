//! A release: one file with an image, what it says about itself, and the signature.
//!
//! | Bytes | Holds |
//! |---|---|
//! | 0 to 3 | The text AURE |
//! | 4 to 5 | Version of this format, 1 |
//! | 6 to 7 | Length of the manifest |
//! | 8 to 71 | Signature of the manifest |
//! | from 72 | Manifest, then the image |
//!
//! Numbers have the lowest byte first. The file ends with the image, whose length and SHA-256 are in
//! the manifest.

use std::{fs, io, path::Path};

use auris_boot::{ImageRecord, Slot};
use auris_ota::Manifest;
use auris_pack::{FlashLayout, layout};
use sha2::{Digest, Sha256};

use crate::{build, output::Failure};

const MAGIC: &[u8; 4] = b"AURE";
const FORMAT: u16 = 1;

pub struct Release<'a> {
    pub signature: [u8; 64],
    pub manifest: &'a [u8],
    pub image: &'a [u8],
}

impl<'a> Release<'a> {
    /// Checks everything but the signature, which only the device can. The error goes behind the
    /// name of the file.
    pub fn read(bytes: &'a [u8]) -> Result<Self, &'static str> {
        const CUT: &str = "is damaged: it is too short";
        let rest = bytes
            .strip_prefix(MAGIC)
            .ok_or("is not a release for `auris ota install`")?;
        let (format, rest) = rest.split_first_chunk().ok_or(CUT)?;
        if u16::from_le_bytes(*format) != FORMAT {
            return Err("has a format that this version of `auris` does not know");
        }
        let (length, rest) = rest.split_first_chunk().ok_or(CUT)?;
        let (signature, rest) = rest.split_first_chunk().ok_or(CUT)?;
        let length = usize::from(u16::from_le_bytes(*length));
        let (manifest, image) = rest.split_at_checked(length).ok_or(CUT)?;
        let about = Manifest::decode(manifest).ok_or("is damaged: its manifest cannot be read")?;
        if image.len() != about.size as usize {
            return Err("is damaged: its image has another length than the manifest says");
        }
        if <[u8; 32]>::from(Sha256::digest(image)) != about.sha256 {
            return Err("is damaged: its image has another checksum than the manifest says");
        }
        Ok(Self {
            signature: *signature,
            manifest,
            image,
        })
    }

    fn bytes(&self) -> Vec<u8> {
        let length = u16::try_from(self.manifest.len()).expect("at most 256");
        [
            MAGIC,
            &FORMAT.to_le_bytes()[..],
            &length.to_le_bytes(),
            &self.signature,
            self.manifest,
            self.image,
        ]
        .concat()
    }
}

/// Writes it, in place of an older release but of no other file.
pub fn write(file: &Path, release: &Release) -> Result<(), Failure> {
    let there = match fs::read(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            return Err(Failure::failed(format!(
                "{} is there already, and cannot be read: {e}. Choose another place with --out",
                file.display()
            )));
        }
        there => there.unwrap_or_default(),
    };
    if !there.is_empty() && !there.starts_with(MAGIC) {
        return Err(Failure::failed(format!(
            "{} is there already, and it is not a release. Choose another place with --out",
            file.display()
        )));
    }
    build::write(file, &release.bytes())
}

/// The program in slot A of a `flash.bin`, with its layout and record.
pub fn image_in(flash: &[u8]) -> Result<(&'static FlashLayout, ImageRecord, &[u8]), Failure> {
    let program = |layout: &'static FlashLayout| {
        let at = layout.boot.image_record(Slot::A) as usize;
        let record = ImageRecord::from_bytes(flash.get(at..)?.first_chunk()?)?;
        let start = layout.boot.slot(Slot::A) as usize;
        let image = flash.get(start..start + record.length as usize)?;
        let whole = record.target == layout.boot.target
            && record.sha256 == <[u8; 32]>::from(Sha256::digest(image));
        whole.then_some((layout, record, image))
    };
    let (layout, record, image) = const { &layout::ALL }.iter().find_map(program).ok_or_else(
        || {
            Failure::failed(
                "there is no whole program in it. Take the file flash.bin that `auris build` makes",
            )
        },
    )?;
    if layout.boot.slot_b.is_none() {
        return Err(Failure::failed(format!(
            "the profile {} has room for one program only, so a device cannot update itself. Use `auris flash`",
            layout.name
        )));
    }
    Ok((layout, record, image))
}

pub fn version([major, minor, patch]: [u16; 3]) -> String {
    format!("{major}.{minor}.{patch}")
}
