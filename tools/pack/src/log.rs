//! The texts of log messages. They are in a part of the program file that no device gets, and the build ID
//! says to which program they belong.
//!
//! In that part, each text is a line: level, file, line and text, with tabs between them. The number of a
//! message is where its line starts. The file for `auris monitor` has the same, with the number in front:
//!
//! ```text
//! auris log texts 1 0123456789abcdef
//! 0x001f  warn  src/main.rs  31  tank {} is at {} C
//! ```

use std::{collections::BTreeMap, error::Error};

use sha2::{Digest, Sha256};

/// The name of that part, as in `auris-sections.x`.
const SECTION: &str = ".auris_log";
const HEADER: &str = "auris log texts 1 ";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    pub level: String,
    pub file: String,
    pub line: u32,
    /// Each value is `{}`, `{:x}`, `{:#x}` or like `{:.2}`. A sign itself is `{{` or `}}`.
    pub text: String,
}

/// The texts of one build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Texts {
    /// The start of the hash of the program, as in its image record.
    pub build: [u8; 8],
    pub texts: BTreeMap<u16, Text>,
}

impl Texts {
    /// Takes them from the compiled program, whose image is `image`. `None` if it logs nothing.
    pub fn of_program(program: &[u8], image: &[u8]) -> Result<Option<Self>, Box<dyn Error>> {
        let Some(section) = section(program).ok_or("the program file is damaged")? else {
            return Ok(None);
        };
        let mut texts = BTreeMap::new();
        let mut start = 0;
        for line in str::from_utf8(section)?.split_inclusive('\n') {
            let number = u16::try_from(start)?;
            texts.insert(
                number,
                text(line.trim_end_matches('\n')).ok_or("a log text is damaged")?,
            );
            start += line.len();
        }
        let hash: [u8; 32] = Sha256::digest(image).into();
        Ok((!texts.is_empty()).then(|| Self {
            build: *hash.first_chunk().expect("it is longer"),
            texts,
        }))
    }

    pub fn to_file(&self) -> String {
        let mut file = format!("{HEADER}{}\n", id(&self.build));
        for (number, t) in &self.texts {
            file += &format!(
                "{number:#06x}\t{}\t{}\t{}\t{}\n",
                t.level, t.file, t.line, t.text
            );
        }
        file
    }

    /// Reads what [`to_file`](Self::to_file) has made. `None` if anything in it is wrong.
    pub fn from_file(file: &str) -> Option<Self> {
        let mut lines = file.lines();
        let build = lines.next()?.strip_prefix(HEADER)?;
        let build = u64::from_str_radix(build, 16)
            .ok()
            .filter(|_| build.len() == 16)?;
        let texts = lines.map(|line| {
            let (number, rest) = line.split_once('\t')?;
            let number = u16::from_str_radix(number.strip_prefix("0x")?, 16).ok()?;
            Some((number, text(rest)?))
        });
        Some(Self {
            build: build.to_be_bytes(),
            texts: texts.collect::<Option<_>>()?,
        })
    }

    /// The name of the file for these.
    pub fn file_name(&self) -> String {
        file_name(&self.build)
    }
}

/// The name of the file with the texts of this build.
pub fn file_name(build: &[u8; 8]) -> String {
    format!("{}.txt", id(build))
}

/// Whether the program in this image has a thread that sends its messages.
pub fn is_sent(image: &[u8]) -> bool {
    let mark = &auris_log::MARK;
    image.windows(mark.len()).any(|bytes| bytes == mark)
}

/// As crash records and `auris build` show it.
fn id(build: &[u8; 8]) -> String {
    format!("{:016x}", u64::from_be_bytes(*build))
}

fn text(line: &str) -> Option<Text> {
    let mut parts = line.splitn(4, '\t');
    Some(Text {
        level: parts.next()?.into(),
        file: parts.next()?.into(),
        line: parts.next()?.parse().ok()?,
        text: parts.next()?.into(),
    })
}

/// Finds the part in a 32-bit ELF file. The inner `None` means that there is no such part.
fn section(file: &[u8]) -> Option<Option<&[u8]>> {
    let word = |at: usize| {
        let bytes = file.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?) as usize)
    };
    let half = |at: usize| Some(word(at)? & 0xFFFF);
    let part = |start: usize, size: usize| file.get(start..start.checked_add(size)?);
    if !file.starts_with(b"\x7fELF\x01\x01") {
        return None;
    }
    // Where the table is, the size of an entry, how many there are, and which one has the names.
    let (table, size, count, names) = (word(32)?, half(46)?, half(48)?, half(50)?);
    let entry = |n: usize| {
        Some((
            table + n * size,
            word(table + n * size + 16)?,
            word(table + n * size + 20)?,
        ))
    };
    let (_, names_at, names_size) = entry(names)?;
    let names = part(names_at, names_size)?;
    for n in 0..count {
        let (at, start, length) = entry(n)?;
        let name = names.get(word(at)?..)?;
        if name
            .strip_prefix(SECTION.as_bytes())
            .is_some_and(|rest| rest.first() == Some(&0))
        {
            return Some(Some(part(start, length)?));
        }
    }
    Some(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file with only what [`section`] reads.
    fn program(name: &str, content: &[u8]) -> Vec<u8> {
        let mut file = vec![0; 52];
        file[..6].copy_from_slice(b"\x7fELF\x01\x01");
        file[32..36].copy_from_slice(&52u32.to_le_bytes());
        file[46..48].copy_from_slice(&40u16.to_le_bytes());
        file[48..50].copy_from_slice(&2u16.to_le_bytes());
        let names = format!("\0{name}\0");
        let start = 52 + 80;
        for (name, at, size) in [
            (0, start, names.len()),
            (1, start + names.len(), content.len()),
        ] {
            let mut entry = [0; 40];
            entry[..4].copy_from_slice(&u32::to_le_bytes(name));
            entry[16..20].copy_from_slice(&(at as u32).to_le_bytes());
            entry[20..24].copy_from_slice(&(size as u32).to_le_bytes());
            file.extend(entry);
        }
        file.extend(names.as_bytes());
        file.extend(content);
        file
    }

    const LINES: &[u8] =
        b"info\tsrc/main.rs\t7\tstart\nwarn\tsrc/a.rs\t31\ttank {} is at {:#x} C\n";

    #[test]
    fn the_texts_come_out_of_a_program_and_back_from_the_file() {
        let texts = Texts::of_program(&program(SECTION, LINES), b"image")
            .unwrap()
            .unwrap();
        assert_eq!(texts.texts.keys().copied().collect::<Vec<_>>(), [0, 25]);
        assert_eq!(texts.texts[&25].text, "tank {} is at {:#x} C");
        assert_eq!(
            (texts.texts[&25].line, &*texts.texts[&25].file),
            (31, "src/a.rs")
        );
        let file = texts.to_file();
        // The hash of the word `image`, from another program.
        assert_eq!(
            texts.file_name(),
            "6105d6cc76af400325e94d588ce511be5bfdbb73b437dc51eca43917d7a43e3d"[..16].to_owned()
                + ".txt"
        );
        assert!(
            file.contains("\n0x0019\twarn\tsrc/a.rs\t31\ttank {} is at {:#x} C\n"),
            "{file}"
        );
        assert_eq!(Texts::from_file(&file), Some(texts));
    }

    #[test]
    fn a_program_without_messages_has_none() {
        assert_eq!(
            Texts::of_program(&program(".rodata", LINES), b"").unwrap(),
            None
        );
        assert_eq!(
            Texts::of_program(&program(".auris_logs", LINES), b"").unwrap(),
            None
        );
        assert_eq!(
            Texts::of_program(&program(SECTION, b""), b"").unwrap(),
            None
        );
    }

    /// Whatever is missing or wrong, there is an error and no text of something else.
    #[test]
    fn damaged_files_are_refused() {
        let whole = program(SECTION, LINES);
        for length in 0..whole.len() {
            assert!(
                Texts::of_program(&whole[..length], b"").is_err(),
                "{length}"
            );
        }
        for at in 0..whole.len() {
            let mut file = whole.clone();
            file[at] ^= 0xFF;
            // Only that it ends without a panic.
            let _ = Texts::of_program(&file, b"");
        }
        let file = Texts::of_program(&whole, b"").unwrap().unwrap().to_file();
        for (from, to) in [
            ("texts 1", "texts 2"),
            ("0x0019", "0x1zzz"),
            ("\t31\t", "\t"),
            ("\tsrc/a.rs", ""),
        ] {
            assert_eq!(Texts::from_file(&file.replace(from, to)), None, "{from}");
        }
        assert_eq!(Texts::from_file(""), None);
    }

    #[test]
    fn the_mark_is_found() {
        assert!(is_sent(&[&[7; 5][..], &auris_log::MARK, b"x"].concat()));
        assert!(!is_sent(b"AurisLogs"));
    }
}
