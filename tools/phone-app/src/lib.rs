//! What the iPhone test app calls. **A test tool, and no app for a product.** The app in `ios` has the radio, the key store
//! and a simple screen. Everything else is in `auris-phone`, and both talk in the lines of `auris_phone::lines`.

use std::{fs::File, os::fd::FromRawFd};

use auris_phone::{
    bridge::{Bad, Bridge, Button},
    story::{
        Role, away, breaks, codes, flight, late, light, now, others, reset, stay, steady, story,
        together,
    },
};

fn play(from: File, to: File, test: i32, times: usize) -> Result<(), Bad> {
    let bridge = Bridge::start(from, to, Button::App)?;
    match test {
        1 => now(story(&bridge)).map(drop)?,
        2 => now(light(&bridge, &bridge.kept()?))?,
        3 => now(breaks(&bridge, &bridge.kept()?, times))?,
        4 => now(away(&bridge, &bridge.kept()?, times))?,
        5 => now(steady(&bridge, &bridge.kept()?, times))?,
        6 => now(codes(&bridge))?,
        7 => now(late(&bridge))?,
        8 => now(reset(&bridge, &bridge.kept()?))?,
        9 => now(flight(&bridge, &bridge.kept()?, times))?,
        10 => now(others(&bridge, &bridge.kept()?))?,
        11 => now(together(&bridge, &bridge.kept()?, Role::Owner, times))?,
        12 => now(stay(&bridge, &bridge.kept()?, Role::Owner, times, 180))?,
        _ => return Err("no such test".into()),
    }
    bridge.end()
}

/// Runs one test, prints what it sees, and gives 0 if all passed. It blocks, so it needs a thread of its own.
///
/// `test` is 1 for the whole story from a factory reset on, 2 for the light, 3 for so many `times` of a broken
/// connection, 4 for the same by carrying the phone away, 5 for the same without a restart of the board, 6 for many
/// wrong codes, 7 for the right code too late, 8 for the old key after a factory reset, 9 for flight
/// mode, 10 to remove all other phones, 11 to be connected for so many seconds at the same time as a user, and 12 for one
/// connection of so many seconds. 1, 6 and 8 remove all phones of the board. The others use the keys that 1, 6 or 8 has stored.
///
/// # Safety
///
/// Both numbers are open files that nothing else uses or closes. This function closes them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn auris_phone_test(from: i32, to: i32, test: i32, times: u32) -> i32 {
    // SAFETY: the caller gives both files away.
    let (from, to) = unsafe { (File::from_raw_fd(from), File::from_raw_fd(to)) };
    match play(from, to, test, times as usize) {
        Ok(()) => {
            println!("phone test done over the radio, all passed");
            0
        }
        Err(why) => {
            println!("FAIL {why}");
            println!("phone test done, FAILED");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Write, pipe},
        os::fd::IntoRawFd,
    };

    #[test]
    fn a_wrong_test_and_a_closed_pipe_are_failures() {
        for (said, test) in [
            (&b"ready\n"[..], 13),
            (b"ready\n", 2),
            (b"failed no\n", 1),
            (b"", 1),
        ] {
            let (from, mut says) = pipe().unwrap();
            let (_hears, to) = pipe().unwrap();
            says.write_all(said).unwrap();
            drop(says);
            // SAFETY: both files are given away here.
            let code =
                unsafe { super::auris_phone_test(from.into_raw_fd(), to.into_raw_fd(), test, 1) };
            assert_eq!(code, 1);
        }
    }
}
