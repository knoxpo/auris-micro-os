//! `auris build` puts this program between Cargo and the compiler, so that the same source gives
//! the same program on every computer.
//!
//! Cargo gives each package a number, from which the compiler makes the names in the program, and
//! their order in flash. In that number is the full path of a package outside the project, and the
//! kind of computer. So the packages for the chip get a number without those two.

use std::{
    env,
    ffi::OsString,
    process::{Command, ExitCode},
};

use sha2::{Digest, Sha256};

use crate::toolchain::TRIPLE;

const VARIABLE: &str = "AURIS_BETWEEN_CARGO_AND_COMPILER";

/// Makes Cargo start this program instead of the compiler, with the compiler as its first word.
pub fn wrap(cargo: &mut Command) -> std::io::Result<()> {
    cargo.env("RUSTC_WRAPPER", env::current_exe()?);
    cargo.env(VARIABLE, "1");
    // Changes nothing in the program. But without another setting, Cargo would take over packages
    // that `cargo build --release` has compiled without this program.
    cargo.args(["--config", "profile.release.split-debuginfo='off'"]);
    Ok(())
}

/// Runs the compiler, if Cargo has started this program for that.
pub fn run() -> Option<ExitCode> {
    env::var_os(VARIABLE)?;
    let mut words = env::args_os().skip(1);
    let compiler = words.next()?;
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let args = same_everywhere(words.collect(), &version);
    let status = Command::new(&compiler).args(args).status();
    Some(match status {
        Ok(status) => ExitCode::from(status.code().and_then(|c| c.try_into().ok()).unwrap_or(1)),
        Err(e) => {
            eprintln!("cannot run {}: {e}", compiler.display());
            ExitCode::FAILURE
        }
    })
}

/// Two packages with the same name, version and features would get the same number. The compiler
/// refuses that.
fn same_everywhere(mut args: Vec<OsString>, version: &str) -> Vec<OsString> {
    let after = |name: &str| {
        args.windows(2)
            .filter(|pair| pair[0] == name)
            .map(|pair| pair[1].to_string_lossy())
            .collect::<Vec<_>>()
    };
    // Build scripts and macros run on this computer.
    if after("--target") != [TRIPLE] {
        return args;
    }
    let about = [
        after("--crate-name"),
        after("--crate-type"),
        after("--cfg"),
        vec![version.into()],
    ];
    let hash = Sha256::digest(format!("{about:?}"));
    let number: String = hash[..8].iter().map(|byte| format!("{byte:02x}")).collect();
    for arg in &mut args {
        if arg.to_string_lossy().starts_with("metadata=") {
            *arg = format!("metadata={number}").into();
        }
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(args: &str, version: &str) -> String {
        let args = args.split(' ').map(OsString::from).collect();
        let args = same_everywhere(args, version);
        let found = args.iter().filter_map(|arg| arg.to_str());
        found
            .filter_map(|arg| arg.strip_prefix("metadata="))
            .collect()
    }

    #[test]
    fn only_the_path_and_the_computer_do_not_count() {
        let chip = format!("--target {TRIPLE}");
        let a = format!("--crate-name a --crate-type lib {chip} --cfg x");
        let first = number(&format!("{a} -C metadata=1 /here/lib.rs"), "1.0.0");
        assert_eq!(first.len(), 16);
        assert_eq!(
            first,
            number(&format!("{a} -C metadata=2 /there/lib.rs"), "1.0.0")
        );
        let others = [
            (a.clone(), "1.0.1"),
            (a.replace("name a", "name b"), "1.0.0"),
            (a.replace("lib", "bin"), "1.0.0"),
            (a.replace("cfg x", "cfg y"), "1.0.0"),
        ];
        for (args, version) in others {
            assert_ne!(first, number(&format!("{args} -C metadata=1"), version));
        }
        // For this computer, nothing changes.
        assert_eq!(number(&a.replace(&chip, "-C metadata=1"), "1.0.0"), "1");
    }
}
