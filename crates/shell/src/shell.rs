//! Both ways in.

use core::{any::Any, fmt::Write};

use auris_link::{Frame, Input};

use crate::{
    commands::{self, Call, Device, Groups},
    mark::{self, Kind},
    message::{MAX_LINE, MAX_NAME, Refusal, Reply, Request, State, is_visible},
    out::{Out, Send, reply},
    program::{Commands, Error},
};

/// Takes what the one reader of the line brings, and runs the commands in it. It is open to whoever has the
/// cable.
pub struct Shell {
    core: Core,
    session: Option<u32>,
    prompt: Prompt,
}

/// What a shell needs, whoever may use it.
pub struct Core {
    program: Program,
    last: Option<Run>,
    /// A command has stopped everything else. Once its reply is on the way, the device restarts.
    restart: bool,
}

/// Apart from the rest, so that a command can run while the shell holds its line.
struct Program {
    name: &'static str,
    groups: Groups,
    commands: &'static Commands,
}

impl Program {
    /// Sets `restart` if the device has to restart after the reply.
    fn call(
        &self,
        line: &str,
        cx: &dyn Any,
        device: &mut dyn Device,
        out: &mut Out,
        restart: &mut bool,
    ) -> Result<Result<(), Error>, Refusal> {
        let mut call = Call {
            name: self.name,
            device,
            out,
            restart,
        };
        commands::run(line, cx, self.groups.0, self.commands, &mut call)
    }
}

/// The last command of the session, for a computer that did not hear of its end.
struct Run {
    number: u16,
    end: Result<Ended, Refusal>,
}

#[derive(Clone, Copy)]
struct Ended {
    length: u16,
    problem: Option<Error>,
}

impl Core {
    /// # Panics
    /// If the name does not have 1 to 32 visible ASCII characters.
    pub fn new(name: &'static str, groups: Groups, commands: &'static Commands) -> Self {
        let fits = (1..=MAX_NAME).contains(&name.len()) && name.bytes().all(is_visible);
        assert!(
            fits,
            "the name for the shell needs 1 to 32 visible ASCII characters"
        );
        Self {
            program: Program {
                name,
                groups,
                commands,
            },
            last: None,
            restart: false,
        }
    }

    pub fn name(&self) -> &'static str {
        self.program.name
    }

    /// How many commands there are.
    pub fn count(&self) -> u8 {
        (self.program.groups.0.len() + self.program.commands.count()) as u8
    }

    /// A new session starts.
    pub fn forget(&mut self) {
        self.last = None;
    }

    /// The number of the last command in this session.
    pub fn last(&self) -> Option<u16> {
        self.last.as_ref().map(|last| last.number)
    }

    pub fn describe(&self, number: usize) -> Reply<'static> {
        let built_in = self.program.groups.0;
        if let Some(c) = built_in.get(number) {
            return Reply::Command {
                app: "",
                name: c.name,
                arguments: c.arguments,
                help: c.help,
            };
        }
        match self.program.commands.get(number - built_in.len()) {
            Some((app, c)) => Reply::Command {
                app,
                name: c.name,
                arguments: c.arguments,
                help: c.help,
            },
            None => Reply::Refused(Refusal::Unknown),
        }
    }

    /// If the line is refused, this keeps the end of the last command.
    pub fn run(
        &mut self,
        number: u16,
        line: &str,
        cx: &dyn Any,
        device: &mut dyn Device,
        send: Send,
    ) -> Result<(), Refusal> {
        let mut out = Out::new(send, Some(number));
        let result = self
            .program
            .call(line, cx, device, &mut out, &mut self.restart)?;
        self.last = Some(Run {
            number,
            end: Ok(Ended {
                length: out.end(),
                problem: result.err(),
            }),
        });
        Ok(())
    }

    /// Keeps that this line was refused, as its end.
    pub fn keep_refusal(&mut self, number: u16, refusal: Refusal) {
        let end = Err(refusal);
        self.last = Some(Run { number, end });
    }

    /// How the last command of this session ended.
    pub fn end(&self) -> Reply<'static> {
        match self.last.as_ref().map(|last| last.end) {
            Some(Ok(Ended { length, problem })) => Reply::Ended {
                length,
                problem: problem.map(|Error(text)| text),
            },
            Some(Err(refusal)) => Reply::Refused(refusal),
            None => Reply::Refused(Refusal::NoSession),
        }
    }

    pub fn restart_if_asked(&mut self, device: &mut dyn Device) {
        if core::mem::take(&mut self.restart) {
            device.restart();
        }
    }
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
    /// `name` is that of the program, and `commands` are its own.
    ///
    /// # Panics
    /// If the name does not have 1 to 32 visible ASCII characters.
    pub fn new(name: &'static str, commands: &'static Commands) -> Self {
        // Whoever starts a shell has the mark in the program.
        mark::leave(Kind::Open);
        Self {
            core: Core::new(name, Groups::LOOK_AND_CONTROL, commands),
            session: None,
            prompt: Prompt {
                open: false,
                line: [0; MAX_LINE],
                length: 0,
                problem: None,
                returned: false,
            },
        }
    }

    /// Takes the next input. A command in it runs before this returns. One of the program gets `cx`.
    ///
    /// `send` gets at most [`MAX_FRAME`](crate::MAX_FRAME) bytes at once, and nothing else may get
    /// between them.
    pub fn take(&mut self, input: &Input, cx: &dyn Any, device: &mut dyn Device, send: Send) {
        match input {
            Input::Frame(frame) => {
                // A program on the computer has the line now, and not a person. The next Enter only opens an
                // empty prompt, so half a line from before never runs.
                self.prompt.open = false;
                self.frame(frame, cx, device, send);
            }
            Input::Text(key) => self.key(*key, cx, device, send),
            // Also if nothing of the line has come yet: it may be its start that is gone.
            Input::Cut => self.prompt.problem = Some("some of this line got lost"),
        }
        self.core.restart_if_asked(device);
    }

    fn frame(&mut self, frame: &Frame, cx: &dyn Any, device: &mut dyn Device, send: Send) {
        let number = frame.number;
        let answer = match Request::read(frame) {
            None => return,
            Some(Request::Open { session }) => {
                if self.session != Some(session) {
                    self.session = Some(session);
                    self.core.forget();
                }
                let (version, state) = device.version().unwrap_or(([0; 3], State::Unknown));
                Reply::Opened {
                    session,
                    version,
                    state,
                    commands: self.core.count(),
                    name: self.core.name(),
                }
            }
            Some(Request::List { command }) => self.core.describe(command.into()),
            Some(Request::Run { session, line }) => {
                self.run(session, number, line, cx, device, send)
            }
            // `read` returns no others.
            Some(_) => return,
        };
        reply(&answer, number, send);
    }

    /// Runs the line, unless that has happened before.
    fn run(
        &mut self,
        session: u32,
        number: u16,
        line: &str,
        cx: &dyn Any,
        device: &mut dyn Device,
        send: Send,
    ) -> Reply<'static> {
        if self.session != Some(session) {
            return Reply::Refused(Refusal::NoSession);
        }
        // How far this number is behind the last one. The numbers start again after 65,535.
        let ahead = match self.core.last() {
            Some(last) => number.wrapping_sub(last) as i16,
            None => 1,
        };
        if ahead < 0 {
            return Reply::Refused(Refusal::TooLate);
        }
        if ahead > 0
            && let Err(refusal) = self.core.run(number, line, cx, device, send)
        {
            return Reply::Refused(refusal);
        }
        self.core.end()
    }

    fn key(&mut self, key: u8, cx: &dyn Any, device: &mut dyn Device, send: Send) {
        let second = core::mem::take(&mut self.prompt.returned) && key == b'\n';
        match key {
            _ if second => {}
            b'\r' | b'\n' => {
                self.prompt.returned = key == b'\r';
                send(b"\r\n");
                if self.prompt.open {
                    self.enter(cx, device, send);
                }
                self.prompt.open = true;
                self.prompt.clear();
                if !self.core.restart {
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
    fn enter(&mut self, cx: &dyn Any, device: &mut dyn Device, send: Send) {
        let line = &self.prompt.line[..self.prompt.length];
        let line = str::from_utf8(line).unwrap_or_default();
        let mut out = Out::new(send, None);
        let result = if let Some(problem) = self.prompt.problem {
            Err(Error(problem))
        } else if line.trim_ascii().is_empty() {
            Ok(())
        } else {
            let core = &mut self.core;
            let ran = core
                .program
                .call(line, cx, device, &mut out, &mut core.restart);
            ran.unwrap_or_else(|why| {
                Err(Error(match why {
                    Refusal::Arguments => {
                        "this command does not take these arguments. Type help to see them"
                    }
                    _ => "there is no such command. Type help to see them",
                }))
            })
        };
        if let Err(Error(problem)) = result {
            let _ = writeln!(out, "{problem}");
        }
        out.end();
    }

    /// Shows the prompt, and what was typed so far.
    fn show(&self, send: Send) {
        let line = &self.prompt.line[..self.prompt.length];
        send(self.core.name().as_bytes());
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
