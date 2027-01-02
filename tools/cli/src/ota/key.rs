//! The key that signs releases, in a file that only its owner may read.

use std::{
    fmt::Write as _,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use p256::ecdsa::{Signature, SigningKey, signature::Signer};
use zeroize::Zeroizing;

use crate::{output::Failure, toolchain};

const FIRST_LINE: &str = "auris private key 1";
/// Room for the file: its longest form has 105 bytes.
const MAX_FILE: usize = 160;

/// Its bytes leave memory when it is dropped.
pub struct PrivateKey {
    pub id: u32,
    key: SigningKey,
}

impl PrivateKey {
    /// Makes a new key. The file must not be there yet.
    pub fn create(file: &Path, id: u32) -> Result<Self, Failure> {
        prepare(file, "the private key")?;
        let mut bytes = Zeroizing::new([0; 32]);
        let key = loop {
            random(&mut *bytes)?;
            // Of 2^32 numbers, about one is too large.
            if let Ok(key) = SigningKey::from_slice(&*bytes) {
                break key;
            }
        };
        let mut text = Zeroizing::new(String::with_capacity(MAX_FILE));
        let _ = write!(text, "{FIRST_LINE}\nid {id}\nkey ");
        for byte in bytes.iter() {
            let _ = write!(text, "{byte:02x}");
        }
        text.push('\n');
        let mut new = open(file)?;
        new.write_all(text.as_bytes())
            .and_then(|()| new.sync_all())
            .map_err(|e| {
                // It is ours, and holds half a key.
                let _ = fs::remove_file(file);
                Failure::failed(format!("cannot write {}: {e}", file.display()))
            })?;
        Ok(Self { id, key })
    }

    /// Never says what is in the file.
    pub fn read(file: &Path) -> Result<Self, Failure> {
        let cannot = |e: io::Error| {
            let hint = match e.kind() {
                io::ErrorKind::NotFound => ". `auris ota key` makes one",
                _ => "",
            };
            Failure::failed(format!(
                "cannot read the private key {}: {e}{hint}",
                file.display()
            ))
        };
        let mut open = File::open(file).map_err(cannot)?;
        check_rights(file, &open)?;
        let mut bytes = Zeroizing::new([0; MAX_FILE]);
        let mut length = 0;
        while length < MAX_FILE {
            match open.read(&mut bytes[length..]).map_err(cannot)? {
                0 => break,
                count => length += count,
            }
        }
        Self::parse(&bytes[..length]).ok_or_else(|| {
            Failure::failed(format!(
                "{} is not a private key that `auris ota key` made",
                file.display()
            ))
        })
    }

    fn parse(bytes: &[u8]) -> Option<Self> {
        let mut lines = str::from_utf8(bytes).ok()?.lines();
        if lines.next()? != FIRST_LINE {
            return None;
        }
        let id = lines.next()?.strip_prefix("id ")?.parse().ok()?;
        let digits = lines.next()?.strip_prefix("key ")?.as_bytes();
        if digits.len() != 64 || lines.next().is_some() {
            return None;
        }
        let mut key = Zeroizing::new([0u8; 32]);
        for (byte, two) in key.iter_mut().zip(digits.chunks(2)) {
            let digit = |c: u8| char::from(c).to_digit(16);
            *byte = (digit(two[0])? << 4 | digit(two[1])?) as u8;
        }
        let key = SigningKey::from_slice(&*key).ok()?;
        Some(Self { id, key })
    }

    /// The same bytes always get the same signature, as RFC 6979 says. So a bad random number
    /// cannot give the key away.
    pub fn sign(&self, bytes: &[u8]) -> [u8; 64] {
        let signature: Signature = self.key.sign(bytes);
        signature.to_bytes().into()
    }

    /// As programs hold it.
    pub fn public(&self) -> [u8; 65] {
        let point = self.key.verifying_key().to_encoded_point(false);
        point.as_bytes().try_into().expect("a whole point")
    }
}

/// Makes the folder for a new file with a secret, and refuses a place where it could get lost.
fn prepare(file: &Path, secret: &str) -> Result<(), Failure> {
    check_new(file)?;
    let folder = match file.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    };
    create_folder(folder)
        .map_err(|e| Failure::failed(format!("cannot create {}: {e}", folder.display())))?;
    check_git(folder, file, secret)
}

fn open(file: &Path) -> Result<File, Failure> {
    open_new(file).map_err(|e| Failure::failed(format!("cannot create {}: {e}", file.display())))
}

/// A new, empty file for a secret, which only its owner can read. `secret` says what it is, for messages.
pub fn create(file: &Path, secret: &str) -> Result<File, Failure> {
    prepare(file, secret)?;
    open(file)
}

pub fn check_rights_of(file: &Path) -> Result<(), Failure> {
    let open = File::open(file).map_err(|e| {
        Failure::failed(format!(
            "cannot read the private key {}: {e}",
            file.display()
        ))
    })?;
    check_rights(file, &open)
}

/// The longest name of a key. That of a product has up to 32 characters, and `-shell` and more can follow it.
const MAX_NAME: usize = 64;

/// A name is also that of two files.
pub fn check_name(name: &str) -> Result<(), Failure> {
    let good = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    if name.is_empty()
        || name.len() > MAX_NAME
        || name.starts_with(['.', '-'])
        || !name.chars().all(good)
    {
        return Err(Failure::usage(format!(
            "{name:?} is no name for a key. Use up to {MAX_NAME} letters, digits, dots, - and _"
        )));
    }
    Ok(())
}

pub fn default_file(name: &str) -> Result<PathBuf, Failure> {
    let keys = toolchain::auris_home()?.join("keys");
    Ok(keys.join(format!("{name}.key")))
}

pub fn check_new(file: &Path) -> Result<(), Failure> {
    if file.symlink_metadata().is_ok() {
        return Err(exists(file));
    }
    Ok(())
}

fn exists(file: &Path) -> Failure {
    Failure::failed(format!(
        "{} is there already, and is never overwritten. Choose another name, or move it away",
        file.display()
    ))
}

/// Writes the public half, unless the same one is there.
pub fn write_public(file: &Path, key: &[u8; 65]) -> Result<(), Failure> {
    if fs::read(file).is_ok_and(|there| there == key) {
        return Ok(());
    }
    let new = OpenOptions::new().write(true).create_new(true).open(file);
    new.and_then(|mut new| new.write_all(key)).map_err(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            return exists(file);
        }
        Failure::failed(format!(
            "cannot write the public key {}: {e}. `auris ota key --public` writes it again",
            file.display()
        ))
    })
}

/// Refuses a place where the next `git add` would take the secret.
fn check_git(folder: &Path, file: &Path, secret: &str) -> Result<(), Failure> {
    let folder = folder
        .canonicalize()
        .map_err(|e| Failure::failed(format!("cannot open {}: {e}", folder.display())))?;
    if !folder.ancestors().any(|f| f.join(".git").exists()) {
        return Ok(());
    }
    let ignored = Command::new("git")
        .arg("-C")
        .arg(&folder)
        .args(["check-ignore", "--quiet", "--"])
        .arg(file.file_name().unwrap_or_default())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if ignored.is_ok_and(|status| status.success()) {
        return Ok(());
    }
    Err(Failure::failed(format!(
        "{} is in a Git repository that would take {secret}. Choose a place outside, or add it to .gitignore first",
        file.display()
    )))
}

/// Makes one folder that only its owner can open. Fails if something has this name already.
#[cfg(unix)]
pub fn create_private_folder(folder: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(folder)
}

/// Folders that it makes are only for their owner.
#[cfg(unix)]
fn create_folder(folder: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)
}

#[cfg(unix)]
fn open_new(file: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(file)
}

#[cfg(unix)]
fn check_rights(file: &Path, open: &File) -> Result<(), Failure> {
    use std::os::unix::fs::MetadataExt;
    let mode = open
        .metadata()
        .map_err(|e| Failure::failed(format!("cannot read {}: {e}", file.display())))?
        .mode();
    if mode & 0o077 != 0 {
        return Err(Failure::failed(format!(
            "other people on this computer may read the private key {0}. Run `chmod 600 {0}`, and make a new key if somebody may have it",
            file.display()
        )));
    }
    Ok(())
}

/// Random numbers of the operating system, at most 256 bytes.
pub fn random(bytes: &mut [u8]) -> Result<(), Failure> {
    from_system(bytes)
        .map_err(|e| Failure::failed(format!("this computer gives no random numbers: {e}")))
}

#[cfg(unix)]
fn from_system(bytes: &mut [u8]) -> io::Result<()> {
    let place = bytes.as_mut_ptr().cast();
    // Both give up to 256 bytes at once, and all of them or an error.
    // SAFETY: the buffer has this length.
    #[cfg(target_os = "linux")]
    let good = unsafe { libc::getrandom(place, bytes.len(), 0) } == bytes.len() as isize;
    // SAFETY: the same.
    #[cfg(not(target_os = "linux"))]
    let good = unsafe { libc::getentropy(place, bytes.len()) } == 0;
    if good {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Auris cannot give a file to its owner alone on Windows yet, so it makes no key there.
#[cfg(windows)]
fn open_new(_: &Path) -> io::Result<File> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(windows)]
pub fn create_private_folder(_: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(windows)]
fn create_folder(_: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "keys cannot be made on Windows yet, because it cannot keep the file from other people there. Make the key on macOS or Linux",
    ))
}

#[cfg(windows)]
fn check_rights(_: &Path, _: &File) -> Result<(), Failure> {
    Ok(())
}

#[cfg(windows)]
fn from_system(_: &mut [u8]) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The key and one signature of RFC 6979, A.2.5, for the text "sample" and SHA-256.
    #[test]
    fn a_signature_is_that_of_the_standard() {
        let text = "auris private key 1\nid 7\nkey c9afa9d845ba75166b5c215767b1d6934e50c3db36e89b127b8a622b120f6721\n";
        let key = PrivateKey::parse(text.as_bytes()).unwrap();
        assert_eq!(key.id, 7);
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(
            hex(&key.sign(b"sample")),
            "efd48b2aacb6a8fd1140dd9cd45e81d69d2c877b56aaf991c34d0ea84eaf3716\
             f7cb1c942d657c41d436c7a1b6e29f65f3e900dbb9aff4064dc4ab2f843acda8"
        );
        assert!(hex(&key.public()).starts_with("0460fed4ba255a9d31c961eb74c6356d68c049b8923b61fa"));
        let zero = "0".repeat(64);
        let zeros = format!("auris private key 1\nid 7\nkey {zero}\n");
        for bad in ["", "auris private key 1", &text[1..], &text[..90], &zeros] {
            assert!(PrivateKey::parse(bad.as_bytes()).is_none(), "{bad:?}");
        }
        for (from, to) in [("id 7", "id x"), ("c9", "é"), ("721\n", "721\nmore\n")] {
            let bad = text.replace(from, to);
            assert!(PrivateKey::parse(bad.as_bytes()).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn names_stay_in_their_folder() {
        for good in ["lamp", "lamp-2.0_x", &"a".repeat(64)] {
            assert!(check_name(good).is_ok());
        }
        for bad in [
            "",
            "../lamp",
            "a/b",
            "a\\b",
            ".lamp",
            "-lamp",
            "lämp",
            &"a".repeat(65),
        ] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
    }
}
