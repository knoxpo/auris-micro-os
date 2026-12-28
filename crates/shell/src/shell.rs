//! Both ways in.

use core::fmt::Write;

use auris_link::{Frame, Input};

use crate::{
    commands::{BUILT_IN, Call, Device, Ready, find},
    mark,
    message::{MAX_LINE, MAX_NAME, Refusal, Reply, Request, State, is_visible},
    out::{Out, Send, reply},
};

/// Takes what the one reader of the line brings, and runs the commands in it.
pub struct Shell {
    name: &'static str,
    session: Option<u32>,
    last: Option<Run>,
    prompt: Prompt,
    /// A command has stopped everything else. Once its reply is on the way, the device restarts.
    restart: bool,
}

/// The last command of the session, for a computer that did not hear of its end.
struct Run {
    number: u16,
    length: u16,
    problem: Option<&'static str>,
}

/// The line that somebody types in a terminal.
struct Prompt {
    /// It shows only after Enter, so that a program with a shell prints what it printed before.
    open: bool,
    line: [u8; MAX_LINE],
    length: usize,
    /// Why this line must not run.
    problem: Option<&'static str>,
    /// Enter came as a carriage return, and some terminals send a line feed too.
    returned: bool,
}

impl Shell {
    /// `name` is that of the program.
    ///
    /// # Panics
    /// If the name does not have 1 to 32 visible ASCII characters.
    pub fn new(name: &'static str) -> Self {
        // Whoever starts a shell has the mark in the program.
        core::hint::black_box(&mark::OPEN);
        let fits = (1..=MAX_NAME).contains(&name.len()) && name.bytes().all(is_visible);
        assert!(
            fits,
            "the name for the shell needs 1 to 32 visible ASCII characters"
        );
        Self {
            name,
            session: None,
            last: None,
            prompt: Prompt {
                open: false,
                line: [0; MAX_LINE],
                length: 0,
                problem: None,
                returned: false,
            },
            restart: false,
        }
    }

    /// Takes the next input. A command in it runs before this returns.
    ///
    /// `send` gets at most [`MAX_FRAME`](crate::MAX_FRAME) bytes at once, and nothing else may get
    /// between them.
    pub fn take(&mut self, input: &Input, device: &mut dyn Device, send: Send) {
        match input {
            Input::Frame(frame) => {
                // A program on the computer has the line now, and not a person. The next Enter only opens an
                // empty prompt, so half a line from before never runs.
                self.prompt.open = false;
                self.frame(frame, device, send);
            }
            Input::Text(key) => self.key(*key, device, send),
            // Also if nothing of the line has come yet: it may be its start that is gone.
            Input::Cut => self.prompt.problem = Some("some of this line got lost"),
        }
        if core::mem::take(&mut self.restart) {
            device.restart();
        }
    }

    fn frame(&mut self, frame: &Frame, device: &mut dyn Device, send: Send) {
        let number = frame.number;
        let answer = match Request::read(frame) {
            None => return,
            Some(Request::Open { session }) => {
                if self.session != Some(session) {
                    self.session = Some(session);
                    self.last = None;
                }
                let (version, state) = device.version().unwrap_or(([0; 3], State::Unknown));
                Reply::Opened {
                    session,
                    version,
                    state,
                    commands: BUILT_IN.len() as u8,
                    name: self.name,
                }
            }
            Some(Request::List { command }) => match BUILT_IN.get(usize::from(command)) {
                Some(command) => Reply::Command {
                    app: "",
                    name: command.name,
                    arguments: command.arguments,
                    help: command.help,
                },
                None => Reply::Refused(Refusal::Unknown),
            },
            Some(Request::Run { session, line }) => {
                match self.run(session, number, line, device, send) {
                    Ok(&Run {
                        length, problem, ..
                    }) => Reply::Ended { length, problem },
                    Err(refusal) => Reply::Refused(refusal),
                }
            }
        };
        reply(&answer, number, send);
    }

    /// Runs the line, unless that has happened before.
    fn run(
        &mut self,
        session: u32,
        number: u16,
        line: &str,
        device: &mut dyn Device,
        send: Send,
    ) -> Result<&Run, Refusal> {
        if self.session != Some(session) {
            return Err(Refusal::NoSession);
        }
        // How far this number is behind the last one. The numbers start again after 65,535.
        let ahead = match &self.last {
            Some(last) => number.wrapping_sub(last.number) as i16,
            None => 1,
        };
        if ahead < 0 {
            return Err(Refusal::TooLate);
        }
        if ahead > 0 {
            let command = find(line)?;
            let mut out = Out::new(send, Some(number));
            let result = self.call(&command, device, &mut out);
            self.last = Some(Run {
                number,
                length: out.end(),
                problem: result.err(),
            });
        }
        self.last.as_ref().ok_or(Refusal::NoSession)
    }

    fn call(
        &mut self,
        command: &Ready,
        device: &mut dyn Device,
        out: &mut Out,
    ) -> Result<(), &'static str> {
        let mut call = Call {
            name: self.name,
            device,
            out,
            restart: false,
        };
        let result = command.run(&mut call);
        self.restart = call.restart;
        result
    }

    fn key(&mut self, key: u8, device: &mut dyn Device, send: Send) {
        let second = core::mem::take(&mut self.prompt.returned) && key == b'\n';
        match key {
            _ if second => {}
            b'\r' | b'\n' => {
                self.prompt.returned = key == b'\r';
                send(b"\r\n");
                if self.prompt.open {
                    self.enter(device, send);
                }
                self.prompt.open = true;
                self.prompt.clear();
                if !self.restart {
                    self.show(send);
                }
            }
            _ if !self.prompt.open => {}
            // Ctrl-C
            3 => {
                self.prompt.clear();
                send(b"^C\r\n");
                self.show(send);
            }
            // Ctrl-L
            12 => {
                send(b"\r\n");
                self.show(send);
            }
            // Backspace, which is one or the other. A line with a problem keeps it.
            8 | 127 => {
                if self.prompt.length > 0 && self.prompt.problem.is_none() {
                    self.prompt.length -= 1;
                    send(b"\x08 \x08");
                }
            }
            key if !is_visible(key) => {
                self.prompt.problem = Some("this line has a character that no command knows");
                send(b"?");
            }
            key => match self.prompt.line.get_mut(self.prompt.length) {
                Some(place) => {
                    *place = key;
                    self.prompt.length += 1;
                    send(&[key]);
                }
                None => self.prompt.problem = Some("this line has more than 120 characters"),
            },
        }
    }

    /// Runs the line that was typed.
    fn enter(&mut self, device: &mut dyn Device, send: Send) {
        let line = &self.prompt.line[..self.prompt.length];
        let mut out = Out::new(send, None);
        let found = match (self.prompt.problem, str::from_utf8(line)) {
            (Some(problem), _) => Err(problem),
            (None, Ok(line)) if !line.trim_ascii().is_empty() => {
                find(line).map(Some).map_err(|refusal| match refusal {
                    Refusal::Arguments => {
                        "this command does not take these arguments. Type help to see them"
                    }
                    _ => "there is no such command. Type help to see them",
                })
            }
            _ => Ok(None),
        };
        let result = match found {
            Ok(Some(command)) => self.call(&command, device, &mut out),
            Ok(None) => Ok(()),
            Err(problem) => Err(problem),
        };
        if let Err(problem) = result {
            let _ = writeln!(out, "{problem}");
        }
        out.end();
    }

    /// Shows the prompt, and what was typed so far.
    fn show(&self, send: Send) {
        let line = &self.prompt.line[..self.prompt.length];
        send(self.name.as_bytes());
        send(b"> ");
        if !line.is_empty() {
            send(line);
        }
    }
}

impl Prompt {
    fn clear(&mut self) {
        self.length = 0;
        self.problem = None;
    }
}
