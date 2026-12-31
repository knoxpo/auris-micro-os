//! Signed start with real keys and signatures, checked with the code of the bootloader. The keys are
//! new in every run, and stay in target/. What the ROM says is in scripts/signed_start_test.sh.
#![cfg(unix)]

use std::{
    fs::{self, OpenOptions},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

use auris_boot::{SIGNATURE_LEN, SIGNED_BY, Slot};
use auris_chip_esp32::image::START_KEY_MAGIC;
use auris_pack::{
    FlashFile, FlashLayout, flash_image,
    layout::{ALL, MICRO, NANO},
    record,
    signing::Key,
};

fn key(name: &str) -> Key {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let file: PathBuf = folder.join(format!("signing-{name}.pem"));
    let _ = fs::remove_file(&file);
    let mut new = OpenOptions::new();
    let new = new.write(true).create_new(true).mode(0o600).open(&file);
    auris_pack::signing::new_key(new.unwrap()).unwrap();
    Key::read(&file).unwrap()
}

/// One segment of 8 bytes for data RAM, which the bootloader accepts.
fn program() -> Vec<u8> {
    let mut bytes = vec![0; 24];
    bytes[..2].copy_from_slice(&[0xE9, 1]);
    bytes[4..8].copy_from_slice(&0x4008_0000u32.to_le_bytes());
    bytes.extend(0x3FFB_0000u32.to_le_bytes());
    bytes.extend(8u32.to_le_bytes());
    bytes.extend([7; 8]);
    bytes
}

/// What tells whether signed start is on. The rest of it never runs here.
fn bootloader(key: Option<&Key>) -> Vec<u8> {
    let mut bytes = vec![0; 100];
    if let Some(key) = key {
        bytes[44..52].copy_from_slice(START_KEY_MAGIC);
        bytes[52..84].copy_from_slice(&key.id());
    }
    bytes
}

/// The version that a device with these contents starts.
fn starts(layout: &FlashLayout, bootloader: &[u8], program: &[u8]) -> Option<[u16; 3]> {
    let record = record(layout, "app", program.to_vec(), "1.2.3").unwrap();
    let flash = flash_image(layout, bootloader, program, &record).unwrap();
    let start = FlashFile::padded(layout, flash).reset().ok()?;
    assert_eq!(start.choice.slot, Slot::A);
    Some(start.choice.image.version)
}

/// What `auris build` refuses, `auris-pack sign` refuses too.
#[test]
fn a_program_with_an_open_shell_is_never_signed() {
    let key = key("open-shell");
    // In the data of the program, as the compiler leaves it.
    let with_mark = |kind: u8| {
        let mut bytes = program();
        bytes.truncate(32);
        bytes[28..].copy_from_slice(&16u32.to_le_bytes());
        [&bytes[..], b"\x01AurisShell\x01", &[kind, 0, 0, 0]].concat()
    };
    for (kind, is_signed) in [(1, false), (2, true)] {
        let signed = key.sign_program(&MICRO, "app.bin", &with_mark(kind), "1.2.3");
        assert_eq!(signed.is_ok(), is_signed, "{kind}");
        if let Err(why) = signed {
            assert!(why.to_string().contains("open to whoever has the cable"));
        }
    }
}

#[test]
fn only_a_program_signed_with_this_key_starts() {
    let (own, other) = (key("own"), key("other"));
    assert_ne!(own.id(), other.id());
    let (on, off) = (bootloader(Some(&own)), bootloader(None));
    for layout in &ALL {
        let signed = own
            .sign_program(layout, "app", &program(), "1.2.3")
            .unwrap();
        assert_eq!(signed.len(), program().len() + SIGNED_BY);
        let started = Some([1, 2, 3]);
        assert_eq!(starts(layout, &on, &signed), started);
        // Signed programs start without signed start too, so it can be turned off at any time.
        assert_eq!(starts(layout, &off, &signed), started);
        assert_eq!(starts(layout, &off, &program()), started);
        assert_eq!(starts(layout, &on, &program()), None);
        assert_eq!(starts(layout, &bootloader(Some(&other)), &signed), None);
    }
    let signed = own
        .sign_program(&MICRO, "app", &program(), "1.2.3")
        .unwrap();
    let other = other
        .sign_program(&MICRO, "app", &program(), "1.2.3")
        .unwrap();
    assert_eq!(starts(&MICRO, &on, &other), None);
    let another_version = own
        .sign_program(&MICRO, "app", &program(), "1.2.4")
        .unwrap();
    assert_eq!(starts(&MICRO, &on, &another_version), None);
    // One wrong bit in every part: the program, the statement, and each part of the signature.
    let signature = signed.len() - SIGNATURE_LEN;
    let parts = [0, 4, 36, 420, 424, 808, 812, 1195, 1196];
    let places = parts.map(|at| signature + at);
    for at in places.into_iter().chain([38, 40, 64, 103]) {
        let mut damaged = signed.clone();
        damaged[at] ^= 1;
        assert_eq!(starts(&MICRO, &on, &damaged), None, "{at}");
    }
    // With a new CRC, only the RSA signature itself is wrong.
    let mut damaged = signed.clone();
    damaged[signature + 900] ^= 1;
    let crc = auris_boot::crc32(&damaged[signature..signature + 1196]);
    damaged[signature + 1196..signature + 1200].copy_from_slice(&crc.to_le_bytes());
    assert_eq!(starts(&MICRO, &on, &damaged), None);
}

#[test]
fn a_bootloader_that_starts_anything_is_not_signed() {
    let key = key("bootloader");
    let refused = key.sign_bootloader(&MICRO, &bootloader(None)).unwrap_err();
    assert!(refused.to_string().contains("without signed start"));
    let mut bootloader = bootloader(Some(&key));
    let signed = key.sign_bootloader(&MICRO, &bootloader).unwrap();
    assert_eq!(signed.len(), 8192);
    assert_eq!(signed[..100], bootloader);
    assert!(signed[100..4096].iter().all(|b| *b == 0xFF));
    // Nano has room for 32 KiB and the signature, and not for a byte more.
    bootloader.resize(NANO.bootloader_limit() as usize, 0);
    assert!(key.sign_bootloader(&NANO, &bootloader).is_ok());
    bootloader.push(0);
    assert!(key.sign_bootloader(&NANO, &bootloader).is_err());
}

#[test]
fn other_files_are_no_keys() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let file = folder.join("signing-none.pem");
    fs::write(&file, "nothing").unwrap();
    for file in [&file, &folder.join("signing-missing.pem")] {
        let error = Key::read(file).err().unwrap().to_string();
        assert!(error.starts_with("openssl refused: "), "{error}");
    }
}
