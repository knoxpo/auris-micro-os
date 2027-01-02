//! Every command with its options. Reading arguments, help, completion and suggestions all come
//! from this one table.

use crate::{
    IS_RELEASE, add, build, clock, completion, crashes, doctor, driver, explain, flash, inspect,
    marketplace, monitor, new, ota, output::Failure, provision, publish, recover, setup, shell,
    start_key, testing, tools, wiring,
};

pub struct Command {
    /// One word, or two if the first one is in [`GROUPS`].
    pub name: &'static str,
    /// One line, for lists.
    pub about: &'static str,
    /// The one word that it takes beside options, or nothing.
    pub word: &'static str,
    /// What to know before using it.
    pub details: &'static str,
    pub options: &'static [Flag],
    pub example: &'static str,
    /// Returns what to print. The second argument says whether to print JSON.
    pub run: fn(&Options, bool) -> Result<String, Failure>,
}

pub struct Flag {
    pub name: &'static str,
    /// Such as `<PORT>`, or nothing if it takes no value.
    pub value: &'static str,
    pub about: &'static str,
}

const fn flag(name: &'static str, value: &'static str, about: &'static str) -> Flag {
    Flag { name, value, about }
}

const LOCKED: Flag = flag(
    "--locked",
    "",
    "fail if Cargo.lock would change. For automatic builds",
);
const RELEASE: Flag = flag(
    "--release",
    "",
    "make a release. auris.toml says what it does with a shell: signed or off",
);
const PORT: Flag = flag(
    "--port",
    "<PORT>",
    "the board's serial port. Without it, AURIS_PORT or the only USB adapter",
);
const SECONDS: Flag = flag("--seconds", "<N>", "stop after this time");
const UNTIL: Flag = flag(
    "--until",
    "<TEXT>",
    "stop when the output contains this text. Fails if it never does",
);
const SCREEN: Flag = flag(
    "--screen",
    "",
    "full screen, to scroll back, search, pause and restart. ? shows its keys\nPlain output if nobody can press a key, or in a small window",
);
const SAVE: Flag = flag(
    "--save",
    "<FILE>",
    "write the output to a new file too, without colours and control codes",
);
const LIMIT: Flag = flag(
    "--seconds",
    "<N>",
    "wait this long for the last line of each file. Without it, 60",
);
const LOG_TEXTS: Flag = flag(
    "--log-texts",
    "<PATH>",
    "file or folder with the texts of log messages, if not in this project",
);

/// The first word of the commands that have two, and what they are about.
pub const GROUPS: [(&str, &str); 7] = [
    ("board", "Check a board file, or start a new one"),
    ("driver", "Start a driver of your own, or run its tests"),
    (
        "inspect",
        "Show the pins, the memory, the crashes, the threads or the sleep of a project",
    ),
    (
        "marketplace",
        "Add, list or remove the package repositories of other people or your own",
    ),
    ("ota", "Sign an update and send it, or recover a device"),
    (
        "tools",
        "Show, choose or remove versions of the compiler and espflash",
    ),
    (
        "time",
        "Set the time of a device, or find the line of a time zone",
    ),
];

pub const COMMANDS: &[Command] = &[
    Command {
        name: "new",
        about: "Create a project",
        word: "<name>",
        details: "Creates a project in a folder called <name>. In a terminal, it asks for what is missing.\nFor a driver of your own, use `auris driver new`.",
        options: &[
            flag(
                "--profile",
                "<ID>",
                "flash budget: nano, lite or micro. The other profiles are planned",
            ),
            flag(
                "--flash-size",
                "<SIZE>",
                "for lite: 1MB or 512KB. Without it, 1MB if that fits",
            ),
            flag("--target", "<ID>", "chip or module, such as esp32-wroom-32"),
            flag(
                "--board",
                "<ID>",
                "known board, such as esp32-devkit-v1. Selects the target as well",
            ),
            flag(
                "--os-path",
                "<DIR>",
                if IS_RELEASE {
                    "not for a release, which gets its own version of Auris by itself"
                } else {
                    "the copy of the Auris repository that this command was built from.\nNeeded, because this command is not a release"
                },
            ),
        ],
        example: if IS_RELEASE {
            "auris new device --profile micro --board esp32-devkit-v1"
        } else {
            "auris new device --profile micro --board esp32-devkit-v1 --os-path ../auris-micro-os"
        },
        run: new::run,
    },
    Command {
        name: "build",
        about: "Compile and check the program, without a board",
        word: "",
        details: "\
Compiles the project in the current folder and its bootloader, checks them, and writes
target/auris/flash.bin, which holds the start of flash with both. It reports how much flash
and memory they take, what is in the program and why, and also writes that to
target/auris/report.json.",
        options: &[RELEASE, LOCKED],
        example: "auris build --locked",
        run: build::run,
    },
    Command {
        name: "flash",
        about: "Build, write it to the board, and restart the board",
        word: "",
        details: "\
Builds, writes the program and the bootloader to the board, and restarts it. Calibration,
factory data and settings on the board stay, if it had the same profile and size before.

With signed start on, the bootloader starts only programs that are signed with the start key of the
project. Without --signed-start, it stays on or off as it is on the board.",
        options: &[
            PORT,
            flag(
                "--signed-start",
                "<on|off>",
                "turn signed start on or off. On needs a key from `auris start-key`",
            ),
            RELEASE,
            flag("--no-build", "", "write the result of the last build"),
            flag(
                "--dry-run",
                "",
                "show what would be written and what stays. Does not open the port",
            ),
            flag(
                "--monitor",
                "",
                "then show the output. Also takes --seconds, --until, --screen, --save\nand --log-texts",
            ),
            SCREEN,
            SAVE,
            LOG_TEXTS,
            SECONDS,
            UNTIL,
            LOCKED,
        ],
        example: "auris flash --monitor",
        run: flash::run,
    },
    Command {
        name: "monitor",
        about: "Restart the board and show its output",
        word: "",
        details: "\
Restarts the board and shows its output until you press Ctrl-C. With --screen, it fills the
window, waits for a board that is unplugged, and connects again.

Log messages of `auris::log` get their texts from the last builds of the project in this folder.",
        options: &[
            PORT,
            SCREEN,
            SAVE,
            LOG_TEXTS,
            flag("--no-reset", "", "do not restart the board"),
            SECONDS,
            UNTIL,
        ],
        example: "auris monitor --until \"hello, running for\" --seconds 10",
        run: monitor::run,
    },
    Command {
        name: "test",
        about: "Run the tests of the project on the board or in the emulator",
        word: "<name>",
        details:
            "\
Each file in tests/ is a whole program with `auris::test`, and needs [[test]] with harness = false
in Cargo.toml. It builds each, writes it to the board, restarts it and reads its lines, one after
another in the order of their names. With <name>, only that one.

It writes over the program on the board, and may use the data that the project stores there.
`auris flash` puts the program back. A test fails if a check failed, a line was lost, the program
panicked or restarted without saying so, the last line did not come in time, or there was no check.",
        options: &[
            PORT,
            flag(
                "--emulator",
                "",
                "run in Espressif's emulator, without a board.\nA pass there is not one of the hardware. `auris setup emulator` installs it",
            ),
            LIMIT,
            LOCKED,
        ],
        example: "auris test queue",
        run: testing::test,
    },
    Command {
        name: "bench",
        about: "Measure on the board, and store the results",
        word: "<name>",
        details: "\
Each file in benches/ is a whole program with `auris::bench`, and needs [[bench]] with
harness = false in Cargo.toml. It builds each, writes it to the board, restarts it and reads its
lines. With <name>, only that one. The results go into benchmarks/ in the project, with the Git ID
of the project, the compiler, the release profile, the board file and the size of the program.

It writes over the program on the board, and may use the data that the project stores there.
`auris flash` puts the program back.",
        options: &[PORT, LIMIT, LOCKED],
        example: "auris bench clock",
        run: testing::bench,
    },
    Command {
        name: "shell",
        about: "Type commands to the program that runs on the board",
        word: "<command>",
        details: "\
Asks the running device, without a restart: which threads there are, how much of their stacks
they used, what the last crashes left. The program needs the feature `shell` of Auris, and can
bring commands of its own.
With <command>, in quotes if it has several words, it runs only that one. Then the exit code is
0 if it worked, 1 if the device says no, 2 for a command or arguments that do not exist, and 3
if no shell answers, the time is over, or nobody knows if the command ran.",
        options: &[
            PORT,
            flag(
                "--app",
                "<NAME>",
                "only this app: its commands, without its name, and what it prints",
            ),
            flag(
                "--timeout",
                "<N>",
                "wait this many seconds for the end of <command>, and not 60",
            ),
            flag(
                "--key",
                "<FILE>",
                "signs for the shell of a release, and not ~/.auris/keys/<program>-shell.key",
            ),
        ],
        example: "auris shell \"priority 1 5\"",
        run: shell::run,
    },
    Command {
        name: "board check",
        about: "Check what is wired to which pin",
        word: "<file>",
        details: "\
Checks the settings and the board file of the project, without a compiler and without a board.
With <file>, it checks only that board file, also outside a project. Every problem has its file,
line and reason, and most have a code, such as HW-001, which `auris explain HW-001` explains.",
        options: &[],
        example: "auris board check boards/device.toml",
        run: wiring::check,
    },
    Command {
        name: "board init",
        about: "Start a new board file",
        word: "<name>",
        details: "\
Writes boards/<name>.toml in the project, with the module that you choose and examples to change.
In a terminal, it asks for what is missing. It changes no other file.",
        options: &[
            flag("--target", "<ID>", "chip or module, such as esp32-wroom-32"),
            flag(
                "--board",
                "<ID>",
                "start with the wiring of a known board, such as esp32-devkit-v1",
            ),
        ],
        example: "auris board init device-2 --target esp32-wroom-32",
        run: wiring::init,
    },
    Command {
        name: "driver new",
        about: "Start a driver of your own",
        word: "<name>",
        details: "\
Writes a package in a folder called <name>, with the code, the settings, a pretended part and its
tests. It passes its tests as it is. Then change it to your part: each place says CHANGE.
In a terminal, it asks for what is missing.",
        options: &[
            flag(
                "--kind",
                "<KIND>",
                "light           a light on a pin (*)\ndimmable-light  a light with a brightness, on PWM (*)\nlight-sensor    a light sensor on I2C (*)\ni2c             any other part on I2C\nspi             any part on SPI\nc               any part on I2C, for code in C\n(*) A board file can name the driver. The program makes the others",
            ),
            flag(
                "--os-path",
                "<DIR>",
                if IS_RELEASE {
                    "not for a release, which gets its own version of Auris by itself"
                } else {
                    "the copy of the Auris repository that this command was built from.\nNeeded, because this command is not a release"
                },
            ),
        ],
        example: if IS_RELEASE {
            "auris driver new acme-opt3001 --kind light-sensor"
        } else {
            "auris driver new acme-opt3001 --kind light-sensor --os-path ../auris-micro-os"
        },
        run: driver::new,
    },
    Command {
        name: "driver test",
        about: "Run the tests of a driver on this computer",
        word: "",
        details: "\
Checks the settings for Auris in the Cargo.toml of the driver in the current folder, and runs its
tests on this computer. Needs no project and no board.",
        options: &[],
        example: "auris driver test",
        run: driver::test,
    },
    Command {
        name: "inspect pins",
        about: "Show which pins are used and which are free",
        word: "",
        details: "\
Shows every pin of the module, what the board file connects to it, and what to know before using
it. Needs no compiler and no board.",
        options: &[],
        example: "auris inspect pins",
        run: inspect::pins,
    },
    Command {
        name: "inspect memory",
        about: "Show what takes the memory",
        word: "",
        details: "\
Builds the project, and shows how full each part of the memory is, with every stack, the largest
variables and what each package takes. It works too if the program is over a limit in flash. It is
measured in the finished program, and not on a running board.",
        options: &[LOCKED],
        example: "auris inspect memory --json",
        run: inspect::memory,
    },
    Command {
        name: "inspect crashes",
        about: "Show the crash records of the board",
        word: "",
        details: "\
Reads the records of the last crashes from the board, the latest first. Each one says which thread
it was, why, and when. The build ID is the one that `auris build` shows. The program on the board
does not have to run. It writes nothing there, but it restarts the board. If a new version is still
on trial, that ends the trial, and the old version comes back.",
        options: &[PORT],
        example: "auris inspect crashes",
        run: crashes::run,
    },
    Command {
        name: "inspect tasks",
        about: "Show the threads of the running program, their stacks and processor time",
        word: "",
        details: "\
Asks the program that runs on the board: its threads, their priorities, what each does now and how
deep its stack went. With the feature `task-times` of `auris`, also how much processor time each has
had since the start. It changes nothing. The program needs the feature `shell` of Auris, or
`task-times`, which brings it. A release answers only the owner of a key.

A device in deep sleep does not answer. Then this command ends with exit code 3.",
        options: &[
            PORT,
            flag(
                "--key",
                "<FILE>",
                "signs for the shell of a release, and not ~/.auris/keys/<program>-shell.key",
            ),
        ],
        example: "auris inspect tasks",
        run: shell::tasks,
    },
    Command {
        name: "inspect power",
        about: "Show how the device sleeps, and what keeps it awake",
        word: "",
        details: "\
Asks the program that runs on the board: how it sleeps, how long it slept, what woke it, how
late a deadline was at most, and which wake locks are held. With `[services.clock]` it also shows
the time, and the device gets that of this computer. It changes nothing else. The program needs the
feature `shell` of Auris. The question itself keeps the device awake for 30 seconds. A release
answers only the owner of a key, and gets no time from this command.

A device in deep sleep does not answer. Then this command ends with exit code 3.",
        options: &[
            PORT,
            flag(
                "--key",
                "<FILE>",
                "signs for the shell of a release, and not ~/.auris/keys/<program>-shell.key",
            ),
        ],
        example: "auris inspect power",
        run: shell::power,
    },
    Command {
        name: "ota key",
        about: "Make the key that signs updates",
        word: "<name>",
        details: "\
Makes a pair of keys. The private one signs, and stays in your home folder, where only you can
read it. It is not encrypted. The public one goes to <name>.pub in the project, and from there
into the program. Without <name>, it is the name of the project. No key is ever overwritten.",
        options: &[
            flag(
                "--file",
                "<FILE>",
                "where the private key goes. Without it, ~/.auris/keys/<name>.key",
            ),
            flag(
                "--id",
                "<N>",
                "number of the key, which releases name. Without it, 1",
            ),
            flag(
                "--public",
                "",
                "make no new key, but write the public one again",
            ),
        ],
        example: "auris ota key",
        run: ota::key,
    },
    Command {
        name: "ota sign",
        about: "Build and sign an update",
        word: "",
        details: "\
Builds the project, signs the program, and writes both to one file, a release:
target/auris/<product>-<version>.ota. A device takes only a version that is higher than its own,
so raise the version in Cargo.toml before.",
        options: &[
            flag(
                "--key",
                "<FILE>",
                "the private key. Without it, ~/.auris/keys/<product>.key",
            ),
            flag("--no-build", "", "sign the result of the last build"),
            flag(
                "--file",
                "<FILE>",
                "sign the program in this flash.bin, also outside a project",
            ),
            flag(
                "--product",
                "<NAME>",
                "as in the program. Without it, the name of the project",
            ),
            flag(
                "--boards",
                "<LIST>",
                "the board revisions that it runs on, such as 1,2. Without it, 1",
            ),
            flag(
                "--epoch",
                "<N>",
                "security epoch, only for a program that does not name its own",
            ),
            flag(
                "--sequence",
                "<N>",
                "number of the release. No device checks it yet. Without it, 0",
            ),
            flag("--out", "<FILE>", "where the release goes"),
            LOCKED,
        ],
        example: "auris ota sign",
        run: ota::sign,
    },
    Command {
        name: "ota install",
        about: "Send a signed update to a device that runs",
        word: "<file>",
        details: "\
Sends a release over the USB cable to a device whose program takes updates. The device checks the
signature first, runs on meanwhile, and restarts at the end. It goes back to its old version if
the new one does not run for five seconds, or does not pass its self-test within a minute. After a
break, the same command goes on where it stopped.",
        options: &[PORT],
        example: "auris ota install target/auris/device-0.2.0.ota",
        run: ota::install,
    },
    Command {
        name: "ota recover",
        about: "Send a program to a device that has none it can start",
        word: "",
        details: "\
Builds, and sends the program to a bootloader that found no good one and waits. The bootloader
writes only slot A, checks the SHA-256, and starts the program. It cannot check who made it, so
anybody with the cable can do this. After a break, the same command goes on where it stopped.",
        options: &[
            PORT,
            RELEASE,
            flag("--no-build", "", "send the result of the last build"),
            LOCKED,
        ],
        example: "auris ota recover",
        run: recover::run,
    },
    Command {
        name: "start-key",
        about: "Make the key for signed start",
        word: "<name>",
        details: "\
Makes the private key that signs programs for signed start, in ~/.auris/keys/<name>.start.pem, where
only you can read it. It is not encrypted. Without <name>, it is the name of the project. From then
on, builds of that project are signed, and `auris flash --signed-start on` makes the bootloader of a
board start nothing else. This is not the secure boot of the chip: whoever has the cable can turn it
off. Needs the program openssl. No key is ever overwritten.",
        options: &[],
        example: "auris start-key",
        run: start_key::run,
    },
    Command {
        name: "provision",
        about: "Give a device its identity and the code for its label",
        word: "",
        details: "\
Makes a random ID and a random label code, writes the ID and a record that checks the code into the
factory data of the board, and reads it back. The code itself goes only into the label file, which
only you can read: ~/.auris/labels/<name>-<identity>.txt. It is never on the screen.

A device that has an identity keeps it, unless you say --replace. Then its printed label is
worthless, and phones that were paired do not recognise it any more, so its program has to forget
them. Programs and settings stay. Run it in a project, which says where the factory data is.

No outside expert has reviewed the pairing yet, so sell no device with such a label.",
        options: &[
            PORT,
            flag(
                "--label",
                "<FILE>",
                "where the label file goes. It must not be there yet",
            ),
            flag(
                "--replace",
                "",
                "give a new identity to a device that has one. Its printed label is worthless then",
            ),
        ],
        example: "auris provision",
        run: provision::run,
    },
    Command {
        name: "time set",
        about: "Give the device the time of this computer",
        word: "",
        details: "\
Sends the time to the program that runs on the board, without a restart, and shows what the device
did with it. `auris flash`, `auris monitor` and `auris shell` do this by themselves, so it is only
for a device that runs already. The program needs `[services.clock]` in auris.toml, and the shell or
a thread that calls `clock::over_cable`. A release takes the time only with this command, only
in its shell, and only from the owner of a key.",
        options: &[
            PORT,
            flag(
                "--key",
                "<FILE>",
                "signs for the shell of a release, and not ~/.auris/keys/<program>-shell.key",
            ),
        ],
        example: "auris time set",
        run: clock::set,
    },
    Command {
        name: "time zone",
        about: "Print the time zone line for auris.toml",
        word: "<place>",
        details: "\
Prints the line for a place such as Europe/Berlin, with its rule for summer time, from the database
of this computer. Without <place>, it takes the time zone of this computer. It changes no file.",
        options: &[],
        example: "auris time zone Asia/Kolkata",
        run: clock::zone,
    },
    Command {
        name: "explain",
        about: "Say why something is in the program, or what a code means",
        word: "<what>",
        details: "\
For a code from a message, such as HW-001, it shows the long version. For a package, a driver, a
device from the board file, or one of radio, ADC, update and battery, it builds the project and
says whether it is in the program, why, and what it takes.",
        options: &[LOCKED],
        example: "auris explain auris-kernel",
        run: explain::run,
    },
    Command {
        name: "add",
        about: "Add a package to the project, after showing what it brings",
        word: "<package>",
        details: "\
Looks at a package in a copy of the project first: where it and every other new package come from,
whether they fit the project, and which of them run code on this computer when they are built.
Then it asks. Before a yes, nothing of them runs and the project does not change. <package> is a
name, or a name with a version, such as acme-pressure@1.2. Without a terminal it does not ask, and
adds only packages that run no code, unless --allow-build-scripts is there, and that bring no new
address into the project, unless --allow-addresses is there. A name with the prefix of a marketplace
is taken from there, and any other one from crates.io.",
        options: &[
            flag("--registry", "<NAME>", publish::REGISTRY_HELP),
            flag(
                "--git",
                "<URL>",
                "take it from this Git repository. --tag or --rev fixes the version",
            ),
            flag("--tag", "<TAG>", "the tag in the Git repository"),
            flag("--rev", "<COMMIT>", "the commit in the Git repository"),
            flag("--path", "<DIR>", "take it from this folder"),
            flag("--features", "<LIST>", "features to turn on, such as a,b"),
            flag(
                "--no-default-features",
                "",
                "without the features that are on by default",
            ),
            flag(
                "--allow-build-scripts",
                "",
                "add it without asking, even if packages run code on this computer",
            ),
            flag(
                "--allow-addresses",
                "",
                "add it without asking, even from a new address",
            ),
        ],
        example: "auris add acme-pressure",
        run: add::run,
    },
    Command {
        name: "publish",
        about: "Put a package into a marketplace of yours",
        word: "",
        details: "\
Checks the package in the current folder, packs it with Cargo, which also builds the packed copy,
and adds it to the clone of a marketplace on this computer, in one commit there. publish in its
Cargo.toml names the marketplace. It pulls the clone first. It never pushes, but shows the command
for it. A version is never replaced. If something fails, the package is not added, and only what was
pulled stays.",
        options: &[],
        example: "auris publish",
        run: publish::run,
    },
    Command {
        name: "marketplace add",
        about: "Add a package repository of GitHub",
        word: "<owner/repo>",
        details: "\
Clones the repository with your own git, checks what marketplace.toml says, shows it, and asks.
From then on, names with its prefix are taken from there. It runs nothing of its packages. For a
private one, it writes two [source] tables into the settings of Cargo, so that Cargo reads the
clone.",
        options: &[
            flag("--yes", "", "add it without asking"),
            flag(
                "--allow-other-address",
                "",
                "also if its address is outside the repository",
            ),
        ],
        example: "auris marketplace add acme/auris-packages",
        run: marketplace::add,
    },
    Command {
        name: "marketplace list",
        about: "Show the marketplaces on this computer",
        word: "",
        details: "Shows every marketplace, with its prefix and address. The official one is built in.",
        options: &[],
        example: "auris marketplace list",
        run: marketplace::list,
    },
    Command {
        name: "marketplace remove",
        about: "Take a marketplace out",
        word: "<owner/repo>",
        details: "\
Deletes what Auris knows of an added marketplace: its entry, its clone, and for a private one the
two tables in the settings of Cargo. Projects and their Cargo.lock stay as they are.",
        options: &[flag(
            "--discard",
            "",
            "also if the clone has commits or changes that are not pushed, which are lost",
        )],
        example: "auris marketplace remove acme/auris-packages",
        run: marketplace::remove,
    },
    Command {
        name: "setup",
        about: "Install the compiler and tools for the ESP32",
        word: "<tool@version>",
        details: "\
Installs what `build` and `flash` need: Espressif's Rust compiler with its linker, and espflash.
In a project, these are the versions that the project uses here. Everything goes to your home
folder, and no password is needed. It shows what is missing and how big it is, and installs
nothing without a yes. Each version gets its own folder, and no toolchain that is there already is
replaced. With <tool@version>, such as esp32-compiler@1.100.0.0 or espflash@4.7.0, it installs only
that, beside the others, and no project uses it because of that. Safe to run again.

`auris setup emulator` installs Espressif's emulator for `auris test --emulator`, on a Mac with
Apple silicon. It uses libraries from Homebrew, and none of them is installed.",
        options: &[
            flag("--yes", "", "install without asking"),
            flag("--dry-run", "", "only show what would be installed"),
        ],
        example: "auris setup --dry-run",
        run: setup::run,
    },
    Command {
        name: "doctor",
        about: "Check this computer and this project",
        word: "",
        details: "\
Checks the programs that Auris needs on this computer and, inside a project, its settings and
its Auris. Every problem comes with its fix. Changes nothing.",
        options: &[flag(
            "--port",
            "<PORT>",
            "check this board too, which restarts it. Without it, no port is opened",
        )],
        example: "auris doctor",
        run: doctor::run,
    },
    Command {
        name: "tools list",
        about: "Show the versions on this computer, and which one counts here",
        word: "",
        details: "\
Shows every ESP32 compiler and espflash on this computer: its version, how much room it takes,
where it is, and whether Auris installed it. A * is at those that count in the current folder.
Below, it says what counts here and who decided that: the environment, this computer, the project
or the Auris release.",
        options: &[],
        example: "auris tools list",
        run: tools::list,
    },
    Command {
        name: "tools use",
        about: "Choose the version of a tool for this project or this computer",
        word: "<tool@version>",
        details: "\
Chooses a version for this project, only on this computer. It is stored in ~/.auris/tools.toml and
not in Git, and every build shows it. The tools are esp32-compiler and espflash. After the @ comes a
version, a path, or for the compiler the name of a toolchain in rustup, such as esp32-compiler@esp.
A version that is missing is installed, after a yes.

With --pin, it goes into the files of the project instead, for everybody. AURIS_ESP32_COMPILER and
AURIS_ESPFLASH choose for one command, and win over everything else.",
        options: &[
            flag("--all", "", "for all projects on this computer"),
            flag(
                "--pin",
                "",
                "write the version into the project. Alone, those of the Auris release",
            ),
            flag(
                "--reset",
                "",
                "end the choice of this computer. Takes only the name of the tool",
            ),
            flag("--yes", "", "install a missing version without asking"),
        ],
        example: "auris tools use esp32-compiler@esp",
        run: tools::choose,
    },
    Command {
        name: "tools remove",
        about: "Delete a version that Auris installed",
        word: "<tool@version>",
        details: "\
Deletes the folder of this version, after a yes, and its name in rustup. It never deletes a tool
that Auris did not install, and none that this computer has chosen with `auris tools use`.",
        options: &[flag("--yes", "", "delete it without asking")],
        example: "auris tools remove esp32-compiler@1.100.0.0",
        run: tools::remove,
    },
    Command {
        name: "completion",
        about: "Print the script that completes with the Tab key",
        word: "<shell>",
        details: "\
Prints the script that completes commands, options and ports with the Tab key, for bash, zsh,
fish or powershell. It works when `auris` is in PATH. Add this line to the file:

  ~/.bashrc    eval \"$(auris completion bash)\"
  ~/.zshrc     eval \"$(auris completion zsh)\"
  $PROFILE     auris completion powershell | Out-String | Invoke-Expression

For fish: auris completion fish > ~/.config/fish/completions/auris.fish",
        options: &[],
        example: "auris completion zsh",
        run: completion::run,
    },
    Command {
        name: "help",
        about: "Show every command, or explain one",
        word: "<command>",
        details: "Shows every command, or explains one of them.",
        options: &[],
        example: "auris help flash",
        run: help,
    },
];

/// Options that every command takes. `main` reads them.
pub const SHARED: &[Flag] = &[
    flag(
        "--json",
        "",
        "print the result as JSON, and never ask. `monitor` prints one JSON object\nper line of output, and one at the end",
    ),
    flag(
        "--no-input",
        "",
        "never ask. So do AURIS_NO_INPUT=1, CI=1 and a pipe instead of a terminal",
    ),
    flag("--help", "", "explain a command. Also -h"),
];
pub const VERSION: Flag = flag("--version", "", "print the version. Also -V");

const EXIT_CODES: &str = "\
exit codes: 0 success, 1 failed, 2 wrong usage, 3 the board was not found or does not answer,
4 a budget is exceeded, 130 a question was cancelled";

impl Command {
    fn flag(&self, name: &str) -> Option<&'static Flag> {
        self.options.iter().find(|flag| flag.name == name)
    }

    pub fn help(&self) -> String {
        let mut usage = format!("usage: auris {}", self.name);
        if !self.word.is_empty() {
            usage += " ";
            usage += self.word;
        }
        usage += " [options]";
        let options: Vec<_> = self.options.iter().chain(SHARED).map(row).collect();
        format!(
            "{}\n\n{usage}\n\n{}\n\nexample: {}",
            self.details,
            table(&options),
            self.example
        )
    }
}

pub fn names() -> impl Iterator<Item = &'static str> {
    COMMANDS.iter().map(|c| c.name)
}

pub fn find(name: &str) -> Result<&'static Command, Failure> {
    COMMANDS.iter().find(|c| c.name == name).ok_or_else(|| {
        let known: Vec<_> = names().collect();
        Failure::usage(format!(
            "there is no command {name}.{} The commands are {}. See auris --help",
            did_you_mean(name, names().chain(GROUPS.map(|(group, _)| group))),
            known.join(", ")
        ))
    })
}

/// The commands that start with this word, if there are several.
pub fn group(name: &str) -> Vec<&'static Command> {
    let is_in = |c: &&Command| {
        c.name
            .split_once(' ')
            .is_some_and(|(first, _)| first == name)
    };
    COMMANDS.iter().filter(is_in).collect()
}

/// The command that these arguments start with, and the rest of them.
fn split(args: &[String]) -> Result<(&'static Command, &[String]), Failure> {
    let (first, rest) = args.split_first().expect("it starts with a command");
    let group = group(first);
    if group.is_empty() {
        return Ok((find(first)?, rest));
    }
    match rest.split_first() {
        Some((second, rest)) if !second.starts_with('-') => {
            Ok((find(&format!("{first} {second}"))?, rest))
        }
        _ => {
            let names: Vec<_> = group
                .iter()
                .map(|c| format!("`auris {}`", c.name))
                .collect();
            Err(Failure::usage(format!(
                "`{first}` needs one more word. Use {}",
                names.join(" or ")
            )))
        }
    }
}

/// Runs the command that these arguments start with, and returns what to print.
pub fn run(args: &[String], json: bool) -> Result<String, Failure> {
    let (command, rest) = split(args)?;
    (command.run)(&Options::parse(command, rest)?, json)
}

/// For `--help` behind these arguments.
pub fn help_for(args: &[String]) -> String {
    match split(args) {
        Ok((command, _)) => command.help(),
        Err(_) => group_help(&args[0]).unwrap_or_else(overview),
    }
}

fn group_help(name: &str) -> Option<String> {
    let (_, about) = GROUPS.iter().find(|(group, _)| *group == name)?;
    let rows: Vec<_> = group(name)
        .iter()
        .map(|c| (c.name.to_owned(), c.about))
        .collect();
    Some(format!(
        "{about}.\n\n{}\n\n`auris <command> --help` explains one command.",
        table(&rows)
    ))
}

/// The commands with what they do, one on each line.
pub fn list() -> String {
    let rows: Vec<_> = COMMANDS
        .iter()
        .map(|c| (c.name.to_owned(), c.about))
        .collect();
    table(&rows)
}

pub fn overview() -> String {
    let shared: Vec<_> = SHARED.iter().chain([&VERSION]).map(row).collect();
    format!(
        "The command line of Auris Micro OS. Alone, in a terminal, it shows a list to choose from.\n\nusage: auris <command> [options]\n\n{}\n\nAll commands:\n{}\n\n`auris <command> --help` explains one command.\n\n{EXIT_CODES}",
        list(),
        table(&shared)
    )
}

fn help(options: &Options, _json: bool) -> Result<String, Failure> {
    match &options.word {
        Some(name) => match group_help(name) {
            Some(help) => Ok(help),
            None => Ok(find(name)?.help()),
        },
        None => Ok(overview()),
    }
}

fn row(flag: &Flag) -> (String, &'static str) {
    let name = format!("{} {}", flag.name, flag.value);
    (name.trim_end().to_owned(), flag.about)
}

fn table(rows: &[(String, &str)]) -> String {
    let width = rows.iter().map(|(name, _)| name.len()).max().unwrap_or(0);
    let lines: Vec<_> = rows
        .iter()
        .map(|(name, about)| {
            let about = about.replace('\n', &format!("\n{:width$}", "", width = width + 4));
            format!("  {name:<width$}  {about}")
        })
        .collect();
    lines.join("\n")
}

/// The arguments of one command.
#[derive(Debug, Default)]
pub struct Options {
    pub word: Option<String>,
    values: Vec<(&'static str, String)>,
}

impl Options {
    pub fn parse(command: &Command, args: &[String]) -> Result<Self, Failure> {
        let mut options = Self::default();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            if !arg.starts_with('-') && !command.word.is_empty() {
                if let Some(word) = &mut options.word {
                    // A command can have two words.
                    if command.name == "help" {
                        *word = format!("{word} {arg}");
                        continue;
                    }
                    return Err(Failure::usage(format!(
                        "`{}` takes one {}, but got {word} and {arg}",
                        command.name,
                        command.word.trim_matches(['<', '>'])
                    )));
                }
                options.word = Some(arg.clone());
                continue;
            }
            let (name, value) = match arg.split_once('=') {
                Some((name, value)) => (name, Some(value.to_owned())),
                None => (arg.as_str(), None),
            };
            let flag = command.flag(name);
            let Some(flag) = flag.filter(|f| !f.value.is_empty() || value.is_none()) else {
                let known = command.options.iter().chain(SHARED).map(|f| f.name);
                return Err(Failure::usage(format!(
                    "`{0}` does not take {arg}.{1} See auris {0} --help",
                    command.name,
                    did_you_mean(name, known)
                )));
            };
            let value = if flag.value.is_empty() {
                String::new()
            } else {
                value
                    .or_else(|| next_value(&mut args))
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| Failure::usage(format!("{name} needs a value")))?
            };
            if options.has(name) {
                // A script may add it to a command that has it already.
                if name == LOCKED.name {
                    continue;
                }
                return Err(Failure::usage(format!("{name} is there twice")));
            }
            options.values.push((flag.name, value));
        }
        Ok(options)
    }

    pub fn has(&self, name: &str) -> bool {
        self.value(name).is_some()
    }

    pub fn value(&self, name: &str) -> Option<&str> {
        let found = self.values.iter().find(|(known, _)| *known == name);
        found.map(|(_, value)| value.as_str())
    }
}

/// Takes the next argument, unless it is another option.
fn next_value(args: &mut std::slice::Iter<'_, String>) -> Option<String> {
    let value = args.as_slice().first().filter(|v| !v.starts_with('-'))?;
    args.next();
    Some(value.clone())
}

/// Names the closest known word, with a space before it, or says nothing if none is close: at
/// most two typing mistakes, and never more than half of the word. It is only a hint. Nothing
/// is guessed and run.
pub fn did_you_mean<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> String {
    // Every option starts with these, so they say nothing.
    let plain = |text: &'a str| text.trim_start_matches('-');
    let word = word.trim_start_matches('-');
    let limit = (word.chars().count() / 2).min(2);
    known
        .into_iter()
        .map(|known| (strsim::osa_distance(word, plain(known)), known))
        .filter(|(distance, _)| *distance <= limit)
        .min_by_key(|(distance, _)| *distance)
        .map_or(String::new(), |(_, known)| {
            format!(" Did you mean {known}?")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_names_every_command_and_option() {
        let all = overview();
        for flag in SHARED.iter().chain([&VERSION]) {
            assert!(all.contains(flag.name), "{}", flag.name);
        }
        for command in COMMANDS {
            let start = format!("  {} ", command.name);
            let mut lines = all.lines().filter(|line| line.starts_with(&start));
            assert!(lines.any(|line| line.ends_with(command.about)), "{all}");
            let own = command.help();
            assert!(own.contains(&format!("usage: auris {}", command.name)));
            assert!(
                command
                    .example
                    .starts_with(&format!("auris {}", command.name))
            );
            for flag in command.options.iter().chain(SHARED) {
                let name = format!("  {} {}", flag.name, flag.value);
                assert!(own.contains(name.trim_end()), "{name}");
                assert!(own.contains(flag.about.lines().next().unwrap()), "{own}");
            }
            for line in own.lines().chain(all.lines()) {
                assert!(line.chars().count() <= 100, "{line}");
            }
        }
    }

    #[test]
    fn a_typing_mistake_gets_a_hint_but_another_word_does_not() {
        for (word, expected) in [
            ("biuld", " Did you mean build?"),
            ("buildd", " Did you mean build?"),
            ("mointr", " Did you mean monitor?"),
            ("nwe", " Did you mean new?"),
            ("inspct", " Did you mean inspect?"),
            ("board chek", " Did you mean board check?"),
            ("erase", ""),
            ("xyz", ""),
            ("n", ""),
            ("", ""),
        ] {
            let known = names().chain(GROUPS.map(|(group, _)| group));
            assert_eq!(did_you_mean(word, known), expected, "{word}");
        }
        let flash = find("flash").ok().unwrap();
        let hint = |arg: &str| format!("{:?}", Options::parse(flash, &[arg.into()]).unwrap_err());
        assert!(hint("--mointor").contains("does not take --mointor. Did you mean --monitor? See"));
        assert!(hint("--dry-run=yes").contains("Did you mean --dry-run?"));
        assert!(!hint("--erase").contains("Did you mean"));
    }

    #[test]
    fn a_command_can_have_two_words() {
        let words = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let args = words("board check x.toml");
        let (command, rest) = split(&args).ok().unwrap();
        assert_eq!((command.name, rest), ("board check", &args[2..]));
        for (line, message) in [
            (
                "board",
                "`board` needs one more word. Use `auris board check` or `auris board init`",
            ),
            (
                "inspect --json",
                "Use `auris inspect pins` or `auris inspect memory` or `auris inspect crashes` or `auris inspect tasks` or `auris inspect power`",
            ),
            (
                "board chek",
                "there is no command board chek. Did you mean board check?",
            ),
        ] {
            let error = split(&words(line)).err().unwrap();
            assert!(error.message().contains(message), "{error:?}");
        }
        let pins = find("inspect pins").ok().unwrap().help();
        assert_eq!(help_for(&words("inspect pins --help")), pins);
        assert!(help_for(&words("board --help")).contains("  board init "));
        // Every group has a line, and every line a group.
        for command in COMMANDS {
            if let Some((first, _)) = command.name.split_once(' ') {
                assert!(GROUPS.iter().any(|(name, _)| *name == first), "{first}");
            }
        }
        assert!(GROUPS.iter().all(|(name, _)| group(name).len() > 1));
    }

    #[test]
    fn only_locked_may_be_repeated() {
        let parse = |name, args: [&str; 2]| {
            Options::parse(find(name).ok().unwrap(), &args.map(str::to_owned))
        };
        assert!(
            parse("build", ["--locked", "--locked"])
                .unwrap()
                .has("--locked")
        );
        assert!(parse("flash", ["--no-build", "--no-build"]).is_err());
    }
}
