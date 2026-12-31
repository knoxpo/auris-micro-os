//! Signs programs for signed start, and bootloaders for the emulator, with an RSA-3072 key.
//! `auris_boot` says what is signed. All cryptography comes from the `openssl` of this computer.
//!
//! The signature is that of Secure Boot v2, with the numbers in little-endian:
//!
//! | Bytes | Holds |
//! |---|---|
//! | 0 to 3 | E7 02 00 00 |
//! | 4 to 35 | The SHA-256 that is signed |
//! | 36 to 811 | The public key: modulus, exponent, and two numbers that speed the check up |
//! | 812 to 1195 | The signature: RSA-PSS with SHA-256 and a salt of 32 bytes |
//! | 1196 to 1199 | CRC-32 of the bytes before |
//! | 1200 to 1215 | Zeros |

use std::{
    env,
    error::Error,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{self, Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
};

use auris_boot::{ImageRecord, SIGNATURE_LEN, Signature, crc32, statement};
use auris_chip_esp32::image;
use sha2::{Digest, Sha256};

use crate::FlashLayout;

const MAGIC: [u8; 4] = [0xE7, 2, 0, 0];
/// Length of the modulus and of a signature.
const RSA_LEN: usize = 384;
const EXPONENT: u32 = 65537;
const KEY_AT: usize = 36;
const SIGNATURE_AT: usize = KEY_AT + KEY_LEN;
const CRC_AT: usize = SIGNATURE_AT + RSA_LEN;
const KEY_LEN: usize = RSA_LEN + 4 + RSA_LEN + 4;
/// What stands before and behind the modulus in a public key of this kind, as openssl writes it.
const DER_START: [u8; 33] = [
    0x30, 0x82, 0x01, 0xA2, 0x30, 0x0D, 0x06, 0x09, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x01,
    0x01, 0x05, 0x00, 0x03, 0x82, 0x01, 0x8F, 0x00, 0x30, 0x82, 0x01, 0x8A, 0x02, 0x82, 0x01, 0x81,
    0x00,
];
const DER_END: [u8; 5] = [2, 3, 1, 0, 1];
/// Behind the key, because the openssl of macOS needs that order.
const PSS: [&str; 8] = [
    "-pkeyopt",
    "digest:sha256",
    "-pkeyopt",
    "rsa_padding_mode:pss",
    "-pkeyopt",
    "rsa_pss_saltlen:32",
    "-pkeyopt",
    "rsa_mgf1_md:sha256",
];
/// A bootloader for Secure Boot v2 fills whole sectors, and its signature is in the next one.
const SECTOR: usize = 4096;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Makes a private key and writes it to a new file that only its owner should be able to read.
pub fn new_key(file: fs::File) -> Result<()> {
    openssl()
        .args(["genpkey", "-algorithm", "RSA", "-pkeyopt"])
        .arg("rsa_keygen_bits:3072")
        .stdout(file)
        .stderr(Stdio::piped())
        .spawn()
        .map_err(no_openssl)?
        .wait_with_output()
        .map_err(Into::into)
        .and_then(checked)?;
    Ok(())
}

/// The key in a file, with its public half as it goes into a signature.
pub struct Key {
    file: PathBuf,
    public: [u8; KEY_LEN],
}

impl Key {
    /// Needs a private RSA key of 3072 bits, without a password.
    pub fn read(file: &Path) -> Result<Self> {
        let der = run(
            openssl()
                .args(["pkey", "-pubout", "-outform", "DER", "-in"])
                .arg(file),
            &[],
        )?;
        let public = modulus(&der).map(public_key).ok_or_else(|| {
            format!(
                "{} is not an RSA key of 3072 bits with the exponent {EXPONENT}",
                file.display()
            )
        })?;
        Ok(Self {
            file: file.into(),
            public,
        })
    }

    /// The SHA-256 of the public half, which a bootloader is built with.
    pub fn id(&self) -> [u8; 32] {
        Sha256::digest(self.public).into()
    }

    /// The signature of a SHA-256. Each one is different, because a part of it is random.
    fn sign(&self, hash: &[u8; 32]) -> Result<[u8; SIGNATURE_LEN]> {
        let mut number = run(
            openssl()
                .args(["pkeyutl", "-sign", "-inkey"])
                .arg(&self.file)
                .args(PSS),
            hash,
        )?;
        number.reverse();
        let mut bytes = [0; SIGNATURE_LEN];
        bytes[..4].copy_from_slice(&MAGIC);
        bytes[4..KEY_AT].copy_from_slice(hash);
        bytes[KEY_AT..SIGNATURE_AT].copy_from_slice(&self.public);
        bytes
            .get_mut(SIGNATURE_AT..SIGNATURE_AT + number.len())
            .filter(|_| number.len() == RSA_LEN)
            .ok_or("openssl made a signature of another length")?
            .copy_from_slice(&number);
        let crc = crc32(&bytes[..CRC_AT]);
        bytes[CRC_AT..CRC_AT + 4].copy_from_slice(&crc.to_le_bytes());
        Ok(bytes)
    }

    /// The program with what signed start needs behind it. It goes into a slot like any other
    /// program, and starts too if signed start is off.
    ///
    /// It refuses one with an open shell. No release has that, and nobody could tell a signed one from a release.
    pub fn sign_program(
        &self,
        layout: &FlashLayout,
        name: &str,
        program: &[u8],
        version: &str,
    ) -> Result<Vec<u8>> {
        if auris_shell::kind_in_image(program) == Some(auris_shell::Kind::Open) {
            return Err(format!(
                "{name} has a shell that is open to whoever has the cable, and such a program is never signed. `auris build --release` makes one without it"
            )
            .into());
        }
        let record = crate::record(layout, name, program.to_vec(), version)?;
        let record = record.first_chunk().and_then(ImageRecord::from_bytes);
        let statement = statement(&record.expect("`record` makes a whole one"));
        let signature = self.sign(&Sha256::digest(statement).into())?;
        Ok([program, &statement, &signature].concat())
    }

    /// A bootloader as Secure Boot v2 wants it. Only for the emulator so far.
    ///
    /// It refuses one that would start any program, because then the signature of the bootloader
    /// would protect nothing.
    pub fn sign_bootloader(&self, layout: &FlashLayout, bootloader: &[u8]) -> Result<Vec<u8>> {
        if image::start_key(bootloader).is_none() {
            return Err("this bootloader is built without signed start".into());
        }
        let mut bytes = bootloader.to_vec();
        bytes.resize(bytes.len().next_multiple_of(SECTOR), 0xFF);
        let signature = self.sign(&Sha256::digest(&bytes).into())?;
        let length = bytes.len() + SECTOR;
        if length > layout.bootloader.size() as usize {
            return Err(
                format!("the signed bootloader is {length} bytes, which is too long").into(),
            );
        }
        bytes.extend(signature);
        bytes.resize(length, 0xFF);
        Ok(bytes)
    }
}

/// The ID of the key in the signature behind a program, if there is one. Does not check it.
pub fn signed_by(image: &[u8]) -> Option<[u8; 32]> {
    let bytes = image.last_chunk::<SIGNATURE_LEN>()?;
    let crc = crc32(&bytes[..CRC_AT]).to_le_bytes();
    let whole = bytes[..4] == MAGIC && bytes[CRC_AT..CRC_AT + 4] == crc;
    whole.then(|| Sha256::digest(&bytes[KEY_AT..SIGNATURE_AT]).into())
}

/// Whether this is a good signature of `hash` with the key that has this ID. An error if this
/// computer cannot find out.
pub fn verify(hash: &[u8; 32], signature: &Signature, id: &[u8; 32]) -> Result<bool> {
    let bytes = &signature.0;
    let public = &bytes[KEY_AT..SIGNATURE_AT];
    if bytes[..4] != MAGIC
        || bytes[4..KEY_AT] != *hash
        || <[u8; 32]>::from(Sha256::digest(public)) != *id
        || bytes[CRC_AT..CRC_AT + 4] != crc32(&bytes[..CRC_AT]).to_le_bytes()
    {
        return Ok(false);
    }
    let backwards = |bytes: &[u8]| bytes.iter().rev().copied().collect::<Vec<u8>>();
    let key = [&DER_START, &backwards(&public[..RSA_LEN])[..], &DER_END].concat();
    let key = Temporary::new("key", &key)?;
    let number = Temporary::new("signature", &backwards(&bytes[SIGNATURE_AT..CRC_AT]))?;
    let output = ask(
        openssl()
            .args(["pkeyutl", "-verify", "-pubin", "-keyform", "DER", "-inkey"])
            .arg(&key.0)
            .arg("-sigfile")
            .arg(&number.0)
            .args(PSS),
        hash,
    )?;
    Ok(output.status.success())
}

/// The modulus in a public key, with the highest byte first.
fn modulus(der: &[u8]) -> Option<&[u8; RSA_LEN]> {
    let bytes = der.strip_prefix(&DER_START)?.strip_suffix(&DER_END)?;
    // The highest bit is set in a number of this many bits, and the lowest one in a product of
    // two primes.
    let bytes: &[u8; RSA_LEN] = bytes.try_into().ok()?;
    (bytes[0] & 0x80 != 0 && bytes[RSA_LEN - 1] & 1 == 1).then_some(bytes)
}

/// The public key as the ROM reads it. The two numbers behind the exponent follow from the
/// modulus, and let the RSA hardware multiply without a division.
fn public_key(modulus: &[u8; RSA_LEN]) -> [u8; KEY_LEN] {
    // The lowest word first.
    let mut n = [0u32; RSA_LEN / 4];
    for (word, bytes) in n.iter_mut().zip(modulus.rchunks(4)) {
        *word = u32::from_be_bytes(bytes.try_into().expect("four bytes"));
    }
    let mut bytes = Vec::with_capacity(KEY_LEN);
    bytes.extend(n.iter().flat_map(|word| word.to_le_bytes()));
    bytes.extend(EXPONENT.to_le_bytes());
    let r = power_of_two(2 * 8 * RSA_LEN, &n);
    bytes.extend(r.iter().flat_map(|word| word.to_le_bytes()));
    // Each round doubles how many of the lowest bits of 1 / n are right.
    let inverse = (0..5).fold(1u32, |x, _| {
        x.wrapping_mul(2u32.wrapping_sub(n[0].wrapping_mul(x)))
    });
    bytes.extend(inverse.wrapping_neg().to_le_bytes());
    bytes.try_into().expect("the parts add up")
}

/// 2^`exponent` modulo `n`, whose highest bit is set. Doubles 1 that many times.
fn power_of_two(exponent: usize, n: &[u32; RSA_LEN / 4]) -> [u32; RSA_LEN / 4] {
    let mut x = [0; RSA_LEN / 4];
    x[0] = 1;
    for _ in 0..exponent {
        let mut carry = 0;
        for word in &mut x {
            let next = *word >> 31;
            *word = *word << 1 | carry;
            carry = next;
        }
        if carry == 1 || x.iter().rev().ge(n.iter().rev()) {
            let mut borrow = false;
            for (word, n) in x.iter_mut().zip(n) {
                let (a, first) = word.overflowing_sub(*n);
                let (b, second) = a.overflowing_sub(borrow.into());
                (*word, borrow) = (b, first || second);
            }
        }
    }
    x
}

fn openssl() -> Command {
    Command::new("openssl")
}

fn no_openssl(error: io::Error) -> Box<dyn Error> {
    match error.kind() {
        io::ErrorKind::NotFound => {
            "signed start needs the program openssl, which is not installed or not in PATH".into()
        }
        _ => format!("cannot run openssl: {error}").into(),
    }
}

/// Runs openssl with this input, whatever it answers.
fn ask(command: &mut Command, input: &[u8]) -> Result<process::Output> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(no_openssl)?;
    // It may stop before it reads anything, and then it says why.
    let _ = child.stdin.take().expect("it is piped").write_all(input);
    Ok(child.wait_with_output()?)
}

fn run(command: &mut Command, input: &[u8]) -> Result<Vec<u8>> {
    ask(command, input).and_then(checked)
}

fn checked(output: process::Output) -> Result<Vec<u8>> {
    if output.status.success() {
        return Ok(output.stdout);
    }
    let text = String::from_utf8_lossy(&output.stderr);
    let reason = text.trim().lines().next().unwrap_or("it gave no reason");
    Err(format!("openssl refused: {reason}").into())
}

/// A file with nothing secret in it, for openssl to read.
struct Temporary(PathBuf);

impl Temporary {
    fn new(name: &str, bytes: &[u8]) -> Result<Self> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let file = format!("auris-{name}-{}-{count}", process::id());
        let file = Self(env::temp_dir().join(file));
        let mut new = fs::File::create_new(&file.0)?;
        new.write_all(bytes)?;
        Ok(file)
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Small numbers that can be checked by hand, in the lowest and the highest word.
    #[test]
    fn a_power_of_two_is_reduced() {
        let mut n = [0; RSA_LEN / 4];
        n[RSA_LEN / 4 - 1] = 0x8000_0000;
        n[0] = 1;
        assert_eq!(power_of_two(0, &n)[0], 1);
        assert_eq!(power_of_two(33, &n)[..2], [0, 2]);
        // 2^3071 is one less than this n, and 2^3072 is twice that.
        assert_eq!(power_of_two(3071, &n)[RSA_LEN / 4 - 1], 0x8000_0000);
        let mut expected = n;
        expected[0] = u32::MAX;
        expected[1..RSA_LEN / 4 - 1].fill(u32::MAX);
        expected[RSA_LEN / 4 - 1] = 0x7FFF_FFFF;
        assert_eq!(power_of_two(3072, &n), expected);
    }

    #[test]
    fn only_a_public_key_of_this_kind_is_taken() {
        let mut number = [0x5A; RSA_LEN];
        number[0] = 0x80;
        number[RSA_LEN - 1] = 1;
        let der = |number: &[u8]| [&DER_START[..], number, &DER_END].concat();
        assert_eq!(modulus(&der(&number)), Some(&number));
        assert_eq!(modulus(&der(&number[1..])), None);
        assert_eq!(modulus(&der(&number)[1..]), None);
        number[0] = 0x7F;
        assert_eq!(modulus(&der(&number)), None);
    }
}
