//! The keys on macOS and Linux. crossterm would wait for the rest of an unfinished key without a
//! limit, and never notices a terminal that is closed.

use std::{
    io, mem, ptr,
    time::{Duration, Instant},
};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

const ESC: u8 = 0x1B;
/// How long to wait for the rest of a key. The Esc key is the start of many others.
const REST: Duration = Duration::from_millis(50);

pub struct Keys {
    /// What was typed and is not used yet.
    bytes: Vec<u8>,
    last: Instant,
}

impl Keys {
    pub fn new() -> Self {
        Self {
            bytes: Vec::new(),
            last: Instant::now(),
        }
    }

    /// Waits at most this long. Fails if the terminal is gone.
    pub fn next(&mut self, mut wait: Duration) -> io::Result<Option<KeyEvent>> {
        loop {
            while let Some((length, key)) = first(&self.bytes) {
                self.bytes.drain(..length);
                if key.is_some() {
                    return Ok(key);
                }
            }
            if !is_readable(wait)? {
                if self.last.elapsed() < REST {
                    return Ok(None);
                }
                let is_esc = mem::take(&mut self.bytes) == [ESC];
                return Ok(is_esc.then(|| KeyCode::Esc.into()));
            }
            wait = Duration::ZERO;
            let mut bytes = [0; 1024];
            // SAFETY: the call writes at most as many bytes as there is room for.
            let count = unsafe { libc::read(0, bytes.as_mut_ptr().cast(), bytes.len()) };
            match count {
                0 => return Err(io::Error::other("the terminal is closed")),
                1.. => self.bytes.extend(&bytes[..count as usize]),
                _ => return unless_signal(None),
            }
            self.last = Instant::now();
        }
    }
}

/// With `select`, because `poll` does not know every terminal on macOS.
fn is_readable(wait: Duration) -> io::Result<bool> {
    let mut wait = libc::timeval {
        tv_sec: 0,
        tv_usec: wait.subsec_micros() as _,
    };
    // SAFETY: a set of files is plain numbers, and everything lives as long as the calls.
    let count = unsafe {
        let mut files: libc::fd_set = mem::zeroed();
        libc::FD_SET(0, &mut files);
        let none = ptr::null_mut();
        libc::select(1, &mut files, none, none, &mut wait)
    };
    if count < 0 {
        return unless_signal(false);
    }
    Ok(count > 0)
}

/// The last error, or this value if only a signal came.
fn unless_signal<T>(value: T) -> io::Result<T> {
    match io::Error::last_os_error() {
        e if e.kind() == io::ErrorKind::Interrupted => Ok(value),
        e => Err(e),
    }
}

/// The length of the first key, and the key if it is a known one. Nothing if the rest is missing.
fn first(bytes: &[u8]) -> Option<(usize, Option<KeyEvent>)> {
    let control = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
    let key = match *bytes.first()? {
        ESC => return after_esc(bytes),
        b'\r' => KeyCode::Enter.into(),
        0x7F => KeyCode::Backspace.into(),
        b'\t' => KeyCode::Tab.into(),
        byte @ 1..=26 => control((byte - 1 + b'a').into()),
        0..0x20 => return Some((1, None)),
        _ => {
            let start = &bytes[..bytes.len().min(4)];
            let valid = match std::str::from_utf8(start) {
                Ok(text) => text,
                Err(e) if e.valid_up_to() > 0 => {
                    std::str::from_utf8(&start[..e.valid_up_to()]).expect("it was checked")
                }
                Err(e) => return e.error_len().map(|length| (length, None)),
            };
            let c = valid.chars().next()?;
            return Some((c.len_utf8(), Some(KeyCode::Char(c).into())));
        }
    };
    Some((1, Some(key)))
}

fn after_esc(bytes: &[u8]) -> Option<(usize, Option<KeyEvent>)> {
    let (length, number) = match *bytes.get(1)? {
        b'[' => {
            let rest = &bytes[2..];
            let end = rest.iter().position(|b| !(0x20..0x40).contains(b))?;
            let number = rest[..end].split(|b| *b == b';').next();
            (end + 3, number.unwrap_or_default())
        }
        b'O' => (3, &[][..]),
        ESC => return Some((1, Some(KeyCode::Esc.into()))),
        // Alt with a key, which is the same as the key alone.
        _ => return Some((1, None)),
    };
    let code = match (*bytes.get(length - 1)?, number) {
        // Not the end of this one, but the start of the next.
        (0..0x20 | 0x7F.., _) => return Some((length - 1, None)),
        (b'A', _) => KeyCode::Up,
        (b'B', _) => KeyCode::Down,
        (b'C', _) => KeyCode::Right,
        (b'D', _) => KeyCode::Left,
        (b'H', _) | (b'~', b"1" | b"7") => KeyCode::Home,
        (b'F', _) | (b'~', b"4" | b"8") => KeyCode::End,
        (b'~', b"3") => KeyCode::Delete,
        (b'~', b"5") => KeyCode::PageUp,
        (b'~', b"6") => KeyCode::PageDown,
        _ => return Some((length, None)),
    };
    Some((length, Some(code.into())))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All keys, and what is left.
    fn keys(mut bytes: &[u8]) -> (Vec<KeyCode>, &[u8]) {
        let mut keys = Vec::new();
        while let Some((length, key)) = first(bytes) {
            keys.extend(key.map(|key| key.code));
            bytes = &bytes[length..];
        }
        (keys, bytes)
    }

    #[test]
    fn keys_are_read_from_their_codes() {
        use KeyCode::{
            Backspace, Char, Delete, Down, End, Enter, Esc, Home, Left, PageDown, PageUp, Right,
            Tab, Up,
        };
        for (bytes, expected) in [
            ("q/\r\x7f", &[Char('q'), Char('/'), Enter, Backspace][..]),
            (
                "\x1b[A\x1b[B\x1bOA\x1bOB\x1b[1;5A",
                &[Up, Down, Up, Down, Up],
            ),
            ("\x1b[H\x1b[1~\x1b[7~\x1bOH", &[Home; 4]),
            ("\x1b[F\x1b[4~\x1b[8~\x1bOF", &[End; 4]),
            ("\x1b[5~\x1b[6~", &[PageUp, PageDown]),
            ("日ä€", &[Char('日'), Char('ä'), Char('€')]),
            ("\x1b[C\x1b[D\x1bOC\x1bOD", &[Right, Left, Right, Left]),
            ("\x1b[3~\t", &[Delete, Tab]),
            // F5, and Alt with a key.
            ("\x1b[15~\x1bx", &[Char('x')]),
            ("\x1b\x1b[A", &[Esc, Up]),
            // A key that was cut off, and the next one.
            ("\x1b[\x1b[A\x1bO\r", &[Up, Enter]),
        ] {
            assert_eq!(
                keys(bytes.as_bytes()),
                (expected.into(), &[][..]),
                "{bytes:?}"
            );
        }
        assert_eq!(keys(b"\xff\xc3q"), (vec![Char('q')], &[][..]));
        assert_eq!(
            first(b"\x03").unwrap().1,
            Some(KeyEvent::new(Char('c'), KeyModifiers::CONTROL))
        );
    }

    #[test]
    fn an_unfinished_key_waits_for_its_rest() {
        for bytes in [
            &b"\x1b"[..],
            b"\x1b[",
            b"\x1b[1;",
            b"\x1bO",
            b"\xc3",
            b"\xe6\x97",
        ] {
            assert_eq!(keys(bytes), (vec![], bytes));
        }
    }
}
