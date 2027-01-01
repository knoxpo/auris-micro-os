//! What all tests share: the command, kept away from real boards and home folders, and a terminal
//! to run it in.
#![allow(dead_code)]

pub mod archives;
pub mod computer;
pub mod registry;

use std::{
    fs::File,
    io::{Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::process::CommandExt,
    },
    path::Path,
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, channel},
    },
    thread,
    time::{Duration, Instant},
};

/// Says that it is the GCC that Auris needs, and does nothing else.
pub const GCC: &str = "[ \"$1\" != --version ] || echo 'xtensa-esp-elf-gcc (crosstool-NG esp-16.1.0_20260609) 16.1.0'";

/// Writes a script that can run.
pub fn program(file: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, format!("#!/bin/sh\n{text}\n")).unwrap();
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// `auris`, which finds no board, no tools and no settings of this computer.
pub fn auris(folder: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_auris"));
    command.current_dir(folder);
    for (name, value) in [
        ("AURIS_TEST_DEV", "no-dev"),
        ("AURIS_HOME", "no-auris"),
        ("HOME", "no-home"),
        ("CARGO_HOME", "no-cargo"),
        ("RUSTUP_HOME", "no-rustup"),
    ] {
        command.env(name, Path::new(env!("CARGO_TARGET_TMPDIR")).join(value));
    }
    for name in [
        "AURIS_PORT",
        "AURIS_ESP32_COMPILER",
        "AURIS_ESPFLASH",
        "AURIS_NO_INPUT",
        "AURIS_TEST_VERSIONS",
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

/// Held while files or processes are made. Otherwise the process of one test could inherit
/// the open board of another, and keep it plugged in.
pub static MAKING: Mutex<()> = Mutex::new(());

/// A pseudo-terminal in place of a board. It has no reset lines.
pub struct Board {
    /// What is written here arrives at the port.
    chip: File,
    /// Keeps the port alive while nobody else has it open.
    _port: OwnedFd,
    pub name: String,
}

impl Board {
    pub fn new() -> Self {
        let (mut chip, mut port, mut name) = (0, 0, [0; 128]);
        let none = std::ptr::null_mut();
        let _making = MAKING.lock();
        // SAFETY: `name` is longer than any name of a terminal, and the call opens both files.
        unsafe {
            let result = libc::openpty(&mut chip, &mut port, name.as_mut_ptr(), none, none.cast());
            assert_eq!(result, 0);
            for file in [chip, port] {
                libc::fcntl(file, libc::F_SETFD, libc::FD_CLOEXEC);
            }
            Self {
                chip: File::from_raw_fd(chip),
                _port: OwnedFd::from_raw_fd(port),
                name: std::ffi::CStr::from_ptr(name.as_ptr())
                    .to_string_lossy()
                    .into_owned(),
            }
        }
    }

    /// Lets the next program open the port. Linux keeps it locked until everybody has closed it,
    /// and `_port` never does. With a real board, nobody else has it open.
    pub fn unlock(&self) {
        // SAFETY: the file is open.
        let result = unsafe { libc::ioctl(self._port.as_raw_fd(), libc::TIOCNXCL as _) };
        assert_eq!(result, 0);
    }

    /// The end of the chip, for a test that plays it.
    pub fn chip(&self) -> File {
        let _making = MAKING.lock();
        self.chip.try_clone().unwrap()
    }

    pub fn print(&mut self, text: &[u8]) {
        self.chip.write_all(text).unwrap();
        thread::sleep(Duration::from_millis(50));
    }
}

/// A program in a terminal of its own.
pub struct Terminal {
    keyboard: File,
    /// Nobody reads the output any more.
    closed: Arc<AtomicBool>,
    /// The program has ended, so what is there now is all of its output.
    ended: Arc<AtomicBool>,
    child: Child,
    output: Receiver<Vec<u8>>,
    pub screen: Screen,
}

impl Terminal {
    pub fn start(mut command: Command, rows: u16, columns: u16) -> Self {
        let making = MAKING.lock();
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
            let result = libc::openpty(&mut ours, &mut theirs, none, none.cast(), &raw mut size);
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
        drop((command, making));
        let mut reader = ours.try_clone().unwrap();
        let (sender, output) = channel();
        let closed = Arc::new(AtomicBool::new(false));
        let is_closed = closed.clone();
        let ended = Arc::new(AtomicBool::new(false));
        let has_ended = ended.clone();
        thread::spawn(move || {
            // Once the last program has closed its end, macOS drops what nobody has read within
            // about a second. On a busy computer, that is too short. So this end stays open.
            let _theirs = theirs;
            let mut bytes = [0; 4096];
            while !is_closed.load(Ordering::Relaxed) {
                // Asked before looking for output, so that none can arrive in between.
                let last = has_ended.load(Ordering::Acquire);
                let mut file = libc::pollfd {
                    fd: reader.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                // SAFETY: the file is open, and the call only changes `file`.
                if unsafe { libc::poll(&mut file, 1, 50) } == 0 {
                    if last {
                        break;
                    }
                    continue;
                }
                let Ok(count @ 1..) = reader.read(&mut bytes) else {
                    break;
                };
                if sender.send(bytes[..count].to_vec()).is_err() {
                    break;
                }
            }
        });
        Self {
            keyboard: ours,
            closed,
            ended,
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
        self.press_bytes(keys.as_bytes());
    }

    pub fn press_bytes(&mut self, keys: &[u8]) {
        // Until the program reads single keys, Ctrl-C would go to the terminal instead.
        thread::sleep(Duration::from_millis(60));
        self.keyboard.write_all(keys).unwrap();
        while let Ok(bytes) = self.output.recv_timeout(Duration::from_millis(150)) {
            self.screen.show(&bytes);
        }
    }

    /// Waits for the end, and returns the exit code.
    #[track_caller]
    pub fn end(&mut self) -> Option<i32> {
        self.status().code()
    }

    #[track_caller]
    pub fn status(&mut self) -> ExitStatus {
        let limit = Duration::from_secs(20);
        let mut end = Instant::now() + limit;
        loop {
            if self.child.try_wait().unwrap().is_some() {
                self.ended.store(true, Ordering::Release);
            }
            match self.output.recv_timeout(Duration::from_millis(10)) {
                Ok(bytes) => {
                    self.screen.show(&bytes);
                    end = Instant::now() + limit;
                }
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) if Instant::now() < end => {}
                Err(RecvTimeoutError::Timeout) => {
                    let _ = self.child.kill();
                    panic!("it does not end:\n{}", self.screen.text());
                }
            }
        }
        self.child.wait().unwrap()
    }

    /// Closes the window, and returns how the program ended.
    #[track_caller]
    pub fn close(self) -> ExitStatus {
        let Self {
            keyboard,
            closed,
            mut child,
            output,
            ..
        } = self;
        closed.store(true, Ordering::Relaxed);
        // The other thread has the terminal open until it ends.
        while output.recv().is_ok() {}
        drop(keyboard);
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            if let Some(status) = child.try_wait().unwrap() {
                return status;
            }
            thread::sleep(Duration::from_millis(20));
        }
        child.kill().unwrap();
        panic!("it goes on without a terminal");
    }

    pub fn resize(&mut self, rows: u16, columns: u16) {
        let size = libc::winsize {
            ws_row: rows,
            ws_col: columns,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: the file is open, and the call only reads `size`.
        unsafe { libc::ioctl(self.keyboard.as_raw_fd(), libc::TIOCSWINSZ as _, &size) };
        (self.screen.rows, self.screen.columns) = (rows.into(), columns.into());
        if self.screen.is_full() {
            self.screen.lines.resize(rows.into(), Vec::new());
        }
    }

    /// Sends a signal, as `kill` does.
    pub fn signal(&self, signal: libc::c_int) {
        // SAFETY: the process is a child that nobody has waited for yet.
        unsafe { libc::kill(self.child.id() as i32, signal) };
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
    /// Whether a line that is too long goes on in the next one.
    pub wraps: bool,
    /// What was there before a program took the whole screen, with the row and the column.
    before: Option<(Vec<Vec<char>>, usize, usize)>,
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
            wraps: true,
            before: None,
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
                    if self.column >= self.columns {
                        assert!(self.wraps, "a line is too long:\n{}", self.text());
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
            ("H", _) => {
                let mut place = number.split(';').map(|n| n.parse().unwrap_or(1));
                let top = self.lines.len().saturating_sub(self.rows);
                self.row = top + place.next().unwrap_or(1) - 1;
                self.column = place.next().unwrap_or(1) - 1;
                assert!(self.row < self.lines.len(), "row {number} is outside");
            }
            ("K", "2") => self.lines[self.row].clear(),
            ("K", _) => self.lines[self.row].truncate(self.column),
            ("J", "2") => {
                let top = self.lines.len().saturating_sub(self.rows);
                self.lines[top..].iter_mut().for_each(Vec::clear);
            }
            ("J", _) => {
                self.lines[self.row].truncate(self.column);
                self.lines.truncate(self.row + 1);
            }
            ("h", "?25") => self.cursor_shown = true,
            ("l", "?25") => self.cursor_shown = false,
            ("h", "?1049") => {
                assert!(!self.is_full(), "it took the screen twice");
                let lines = std::mem::replace(&mut self.lines, vec![Vec::new(); self.rows]);
                self.before = Some((lines, self.row, self.column));
            }
            ("l", "?1049") => {
                (self.lines, self.row, self.column) = self.before.take().expect("it has it");
            }
            ("h", "?7") => self.wraps = true,
            ("l", "?7") => self.wraps = false,
            ("m" | "h" | "l", _) => {}
            _ => panic!("unknown code {number}{name}"),
        }
    }

    /// Whether a program has the whole screen.
    pub fn is_full(&self) -> bool {
        self.before.is_some()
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
