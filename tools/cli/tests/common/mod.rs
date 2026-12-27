//! What all tests share: the command, kept away from real boards and home folders, and a terminal
//! to run it in.
#![allow(dead_code)]

use std::{
    fs::File,
    io::{Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::process::CommandExt,
    },
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, RecvTimeoutError, channel},
    thread,
    time::{Duration, Instant},
};

/// `auris`, which finds no board, no tools and no settings of this computer.
pub fn auris(folder: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_auris"));
    command.current_dir(folder);
    for (name, value) in [
        ("AURIS_TEST_DEV", "no-dev"),
        ("AURIS_HOME", "no-auris"),
        ("HOME", "no-home"),
        ("CARGO_HOME", "no-cargo"),
    ] {
        command.env(name, Path::new(env!("CARGO_TARGET_TMPDIR")).join(value));
    }
    for name in [
        "AURIS_PORT",
        "AURIS_NO_INPUT",
        "CI",
        "NO_COLOR",
        "CLICOLOR",
        "CLICOLOR_FORCE",
    ] {
        command.env_remove(name);
    }
    command.env("TERM", "xterm-256color");
    command
}

/// Names that this system gives to USB adapters.
pub const BOARD_1: &str = if cfg!(target_os = "macos") {
    "cu.usbserial-1"
} else {
    "ttyUSB1"
};
pub const BOARD_2: &str = if cfg!(target_os = "macos") {
    "cu.usbserial-2"
} else {
    "ttyUSB2"
};

pub const UP: &str = "\x1b[A";
pub const DOWN: &str = "\x1b[B";
pub const ENTER: &str = "\r";
pub const ESC: &str = "\x1b";
pub const CTRL_C: &str = "\x03";

/// A program in a terminal of its own.
pub struct Terminal {
    keyboard: File,
    child: Child,
    output: Receiver<Vec<u8>>,
    pub screen: Screen,
}

impl Terminal {
    pub fn start(mut command: Command, rows: u16, columns: u16) -> Self {
        let (mut ours, mut theirs) = (0, 0);
        let mut size = libc::winsize {
            ws_row: rows,
            ws_col: columns,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        let none = std::ptr::null_mut();
        // SAFETY: the call opens both files, and both are owned from here on.
        let (ours, theirs) = unsafe {
            let result = libc::openpty(&mut ours, &mut theirs, none, none.cast(), &mut size);
            assert_eq!(result, 0);
            for file in [ours, theirs] {
                libc::fcntl(file, libc::F_SETFD, libc::FD_CLOEXEC);
            }
            (File::from_raw_fd(ours), File::from_raw_fd(theirs))
        };
        let same = || Stdio::from(theirs.try_clone().unwrap());
        command.stdin(same()).stdout(same()).stderr(same());
        // SAFETY: both calls are allowed between fork and exec. They make this the terminal
        // that Ctrl-C acts on.
        unsafe {
            command.pre_exec(|| {
                // scripts/check.sh runs the tests in the background, where Ctrl-C is ignored.
                libc::signal(libc::SIGINT, libc::SIG_DFL);
                libc::setsid();
                libc::ioctl(0, libc::TIOCSCTTY as _, 0);
                Ok(())
            })
        };
        let child = command.spawn().unwrap();
        drop((command, theirs));
        let mut reader = ours.try_clone().unwrap();
        let (sender, output) = channel();
        thread::spawn(move || {
            let mut bytes = [0; 4096];
            while let Ok(count @ 1..) = reader.read(&mut bytes) {
                if sender.send(bytes[..count].to_vec()).is_err() {
                    break;
                }
            }
        });
        Self {
            keyboard: ours,
            child,
            output,
            screen: Screen::new(rows.into(), columns.into()),
        }
    }

    /// Reads until this text is there.
    #[track_caller]
    pub fn wait_for(&mut self, text: &str) {
        let end = Instant::now() + Duration::from_secs(20);
        while !self.screen.text().contains(text) {
            let left = end.saturating_duration_since(Instant::now());
            match self.output.recv_timeout(left) {
                Ok(bytes) => self.screen.show(&bytes),
                Err(_) => panic!("{text:?} is not on the screen:\n{}", self.screen.text()),
            }
        }
    }

    /// Types this, and waits until the screen stays the same.
    pub fn press(&mut self, keys: &str) {
        // Until the program reads single keys, Ctrl-C would go to the terminal instead.
        thread::sleep(Duration::from_millis(60));
        self.keyboard.write_all(keys.as_bytes()).unwrap();
        while let Ok(bytes) = self.output.recv_timeout(Duration::from_millis(150)) {
            self.screen.show(&bytes);
        }
    }

    /// Waits for the end, and returns the exit code.
    #[track_caller]
    pub fn end(&mut self) -> Option<i32> {
        loop {
            match self.output.recv_timeout(Duration::from_secs(20)) {
                Ok(bytes) => self.screen.show(&bytes),
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    self.child.kill().unwrap();
                    panic!("it does not end:\n{}", self.screen.text());
                }
            }
        }
        self.child.wait().unwrap().code()
    }

    pub fn process(&self) -> u32 {
        self.child.id()
    }

    /// Whether typed text is shown again, as in a shell. It is off while a question waits.
    pub fn echoes(&self) -> bool {
        // SAFETY: a termios is plain numbers, and the file is open.
        unsafe {
            let mut settings: libc::termios = std::mem::zeroed();
            libc::tcgetattr(self.keyboard.as_raw_fd(), &mut settings);
            settings.c_lflag & libc::ECHO != 0
        }
    }
}

/// Knows as much of a terminal as `auris` uses.
pub struct Screen {
    rows: usize,
    columns: usize,
    /// Also those that have scrolled away at the top.
    lines: Vec<Vec<char>>,
    row: usize,
    column: usize,
    pub cursor_shown: bool,
    /// Everything that arrived.
    pub raw: Vec<u8>,
    /// The start of a character or an escape code.
    rest: Vec<u8>,
}

impl Screen {
    fn new(rows: usize, columns: usize) -> Self {
        Self {
            rows,
            columns,
            lines: vec![Vec::new()],
            row: 0,
            column: 0,
            cursor_shown: true,
            raw: Vec::new(),
            rest: Vec::new(),
        }
    }

    fn show(&mut self, bytes: &[u8]) {
        self.raw.extend(bytes);
        self.rest.extend(bytes);
        let known = match std::str::from_utf8(&self.rest) {
            Ok(text) => text.len(),
            Err(e) => e.valid_up_to(),
        };
        let bytes: Vec<u8> = self.rest.drain(..known).collect();
        let mut text = std::str::from_utf8(&bytes).unwrap();
        while let Some(c) = text.chars().next() {
            if let Some(code) = text.strip_prefix("\x1b[") {
                let Some(end) = code.find(|c: char| c.is_ascii_alphabetic()) else {
                    self.rest.splice(..0, text.bytes());
                    return;
                };
                self.code(&code[..end], &code[end..=end]);
                text = &code[end + 1..];
                continue;
            }
            text = &text[c.len_utf8()..];
            match c {
                '\r' => self.column = 0,
                '\n' => self.down(),
                c if c.is_control() => {}
                c => {
                    if self.column == self.columns {
                        self.column = 0;
                        self.down();
                    }
                    let line = &mut self.lines[self.row];
                    line.resize(line.len().max(self.column + 1), ' ');
                    line[self.column] = c;
                    self.column += 1;
                }
            }
        }
    }

    fn down(&mut self) {
        self.row += 1;
        if self.row == self.lines.len() {
            self.lines.push(Vec::new());
        }
    }

    fn code(&mut self, number: &str, name: &str) {
        let count = number.parse().unwrap_or(1);
        match (name, number) {
            // It stops at the top of the window.
            ("A", _) => {
                let top = self.lines.len().saturating_sub(self.rows);
                self.row = self.row.saturating_sub(count).max(top);
            }
            ("B", _) => self.row = (self.row + count).min(self.lines.len() - 1),
            ("C", _) => self.column += count,
            ("D", _) => self.column = self.column.saturating_sub(count),
            ("G", _) => self.column = count - 1,
            ("K", "2") => self.lines[self.row].clear(),
            ("K", _) => self.lines[self.row].truncate(self.column),
            ("J", _) => {
                self.lines[self.row].truncate(self.column);
                self.lines.truncate(self.row + 1);
            }
            ("h", "?25") => self.cursor_shown = true,
            ("l", "?25") => self.cursor_shown = false,
            ("m" | "h" | "l", _) => {}
            _ => panic!("unknown code {number}{name}"),
        }
    }

    /// Everything, with what has scrolled away.
    pub fn text(&self) -> String {
        let lines = self.lines.iter();
        let lines: Vec<_> = lines
            .map(|line| line.iter().collect::<String>().trim_end().to_owned())
            .collect();
        lines.join("\n")
    }

    pub fn count(&self, text: &str) -> usize {
        self.text().matches(text).count()
    }

    pub fn has_colours(&self) -> bool {
        let raw = String::from_utf8_lossy(&self.raw);
        raw.split("\x1b[").skip(1).any(|rest| {
            rest.find(|c: char| c.is_ascii_alphabetic())
                .is_some_and(|end| rest[end..].starts_with('m'))
        })
    }
}
