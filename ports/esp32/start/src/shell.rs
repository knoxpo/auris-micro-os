//! Commands on the running device, over the serial line, beside the text that the program prints.

use core::fmt;

use auris_chip_esp32::console::Console;
use auris_kernel::ThreadCx;
use auris_shell::{Commands, MAX_FRAME, Named, PUBLIC_KEY_LEN};

/// Not in a release with `release = "off"`.
#[cfg(not(feature = "shell-off"))]
pub(crate) mod answers;

/// The stack that the thread of [`over_cable`] needs: 4 KiB in a development build. In a signed release, 16 KiB,
/// because the check of a signature takes most of it. Without the shell, 2 KiB for a thread that only ends.
pub const STACK: usize = stack();

const fn stack() -> usize {
    if cfg!(feature = "shell-off") {
        2 * 1024
    } else if cfg!(feature = "shell-signed") {
        16 * 1024
    } else {
        4 * 1024
    }
}

/// Who the shell belongs to.
pub struct Access {
    /// 1 to 32 visible ASCII characters. The prompt shows it.
    pub product: &'static str,
    /// Who may use the shell of a release, each with the ID that the key was made with. `auris ota key
    /// lamp-shell --id 2` makes one. It has to be another key than those for updates: one of
    /// `update::Product` does not open the shell.
    ///
    /// A development build is open and does not look at them, so the list may be empty there. A release with
    /// `release = "signed"` needs at least one.
    pub keys: &'static [(u32, [u8; PUBLIC_KEY_LEN])],
}

// Inlined in a signed release, because the compiler has to see the list of keys.
//
/// Answers commands that come over the cable, from a program on the computer or from a person at a
/// serial terminal, who presses Enter first. Before that, it prints nothing.
///
/// The built-in commands are `crashes`, `help`, `priority`, `restart`, `threads`, `uptime` and `version`.
/// `commands` are those of the program, from `shell::commands!` or `shell::apps!`. They run in this
/// thread, on its stack, and nothing else gets an answer until one has ended.
///
/// In a release, `auris.toml` decides. With `release = "signed"`, only the owner of a key in `access` can use
/// the shell, with `auris shell`. There is no prompt for a terminal, and `restart` and `priority` are there only
/// if `commands` names `control`. With `release = "off"`, this ends the thread at once.
///
/// The thread takes all serial input, so nothing else can read it. If another thread has it already, this
/// one says so and ends. For a program that takes updates too, there is `update::with_shell`.
#[cfg_attr(feature = "shell-signed", inline(always))]
pub fn over_cable(cx: ThreadCx, access: &Access, commands: &'static Commands) -> ! {
    #[cfg(feature = "shell-off")]
    {
        let _ = (access, commands);
        cx.exit()
    }
    #[cfg(not(feature = "shell-off"))]
    {
        answers::look_for_keys(access);
        answers::answer(cx, access, commands)
    }
}

/// Behind `shell::println!`. Each line goes out at once if it has room in the send buffer, so nothing that
/// another thread prints gets into it.
#[doc(hidden)]
pub fn print(app: &str, text: fmt::Arguments) {
    struct Line {
        text: [u8; MAX_FRAME],
        length: usize,
    }
    impl Line {
        fn flush(&mut self) {
            let text = &self.text[..core::mem::take(&mut self.length)];
            while !Console::send_together(text) {}
        }
    }
    impl fmt::Write for Line {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            for byte in text.bytes() {
                if self.length == MAX_FRAME {
                    self.flush();
                }
                self.text[self.length] = byte;
                self.length += 1;
                if byte == b'\n' {
                    self.flush();
                }
            }
            Ok(())
        }
    }
    let mut line = Line {
        text: [0; MAX_FRAME],
        length: 0,
    };
    let _ = fmt::write(&mut line, format_args!("{}\n", Named(app, text)));
}
