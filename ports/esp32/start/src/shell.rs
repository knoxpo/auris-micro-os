//! Commands on the running device, over the serial line, beside the text that the program prints.

use core::{
    fmt,
    ptr::null_mut,
    sync::atomic::{AtomicPtr, Ordering::Relaxed},
};

use auris_chip_esp32::{console::Console, pin::Pin};
use auris_kernel::ThreadCx;
pub use auris_shell::Access;
use auris_shell::{Commands, MAX_FRAME, Named};

/// Not in a release with `release = "off"`.
#[cfg(not(feature = "shell-off"))]
pub(crate) mod answers;

/// The stack that the thread of [`over_cable`] needs: 6 KiB in a development build, or 8 KiB with the feature `settings` or `storage`. In a signed release, 16 KiB,
/// because the check of a signature takes most of it. Without the shell, 2 KiB for a thread that only ends.
///
/// The commands of the program run on this stack too. One that needs more than about 1.5 KiB, such as for an
/// array, needs a larger one: `stack = shell::STACK + 4096`. A plain number may be too small for a release.
pub const STACK: usize = stack();

const fn stack() -> usize {
    if cfg!(feature = "shell-off") {
        2 * 1024
    } else if cfg!(feature = "shell-signed") {
        16 * 1024
    } else if cfg!(any(feature = "settings", feature = "storage")) {
        8 * 1024
    } else {
        6 * 1024
    }
}

// Inlined in a signed release, because the compiler has to see the list of keys.
//
/// Answers commands that come over the cable, from a program on the computer or from a person at a
/// serial terminal, who presses Enter first. Before that, it prints nothing.
///
/// The built-in commands are `crashes`, `help`, `power`, `priority`, `restart`, `threads`, `uptime` and `version`.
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

/// Lets the commands for the tree of names ask the chip. In a release without a shell, nobody asks.
#[doc(hidden)]
pub fn with_facts(cx: &ThreadCx, work: &mut dyn FnMut(&mut dyn auris_shell::tree::Facts)) {
    #[cfg(feature = "shell-off")]
    let _ = (cx, work);
    #[cfg(not(feature = "shell-off"))]
    answers::with_facts(cx, work);
}

/// Writes what the power service knows about the battery.
type ShowBattery = fn(&ThreadCx, &mut dyn fmt::Write) -> fmt::Result;
static BATTERY: AtomicPtr<()> = AtomicPtr::new(null_mut());

/// From now on, the command `power` calls this at its end. A program without a battery never does, and so holds
/// none of its code.
#[doc(hidden)]
pub fn show_battery(show: ShowBattery) {
    BATTERY.store(show as *mut (), Relaxed);
}

#[cfg(not(feature = "shell-off"))]
fn battery(cx: &ThreadCx, out: &mut dyn fmt::Write) -> fmt::Result {
    let show = BATTERY.load(Relaxed);
    if show.is_null() {
        return Ok(());
    }
    // SAFETY: only `show_battery` writes it, with a function of this type.
    unsafe { core::mem::transmute::<*mut (), ShowBattery>(show)(cx, out) }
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

/// Behind the command `pins` of a board module: each pin with how the chip has it set up, and its level. It only
/// reads registers, so no pin changes.
#[doc(hidden)]
pub fn pins(out: &mut auris_shell::Out, list: &[(&str, u8)]) -> auris_shell::Result {
    use core::fmt::Write;

    writeln!(out, "{:<20}  GPIO  SET UP AS   LEVEL", "NAME")?;
    for &(name, number) in list {
        // A board file has only pins that a program may use.
        let Some(pin) = Pin::new(number) else {
            continue;
        };
        let (drives, open_drain, reads) = pin.set_up();
        let set_up = match (drives, open_drain, reads) {
            (true, true, _) => "open drain",
            (true, false, _) => "output",
            (false, _, true) => "input",
            (false, _, false) => "-",
        };
        let level = match (reads, reads && pin.read()) {
            (false, _) => "-",
            (true, false) => "low",
            (true, true) => "high",
        };
        writeln!(out, "{name:<20}  {number:>4}  {set_up:<10}  {level}")?;
    }
    Ok(())
}
