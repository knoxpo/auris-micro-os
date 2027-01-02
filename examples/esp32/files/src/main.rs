//! Keeps a list of its starts in flash and in RAM, with the same code for both. The one in flash grows with each
//! start, and the one in RAM always has one line.
//!
//! `scripts/run.sh files 10 "files done"`. In flash, it only writes to the 64 KiB of its volume.
#![no_std]
#![no_main]

use auris::{Duration, ThreadCx, println};
use storage::{Error, Files, Open};

auris::storage!();

#[auris::main(priority = 5, stack = 8192)]
fn files(cx: ThreadCx) -> ! {
    if let Err(e) = starts(&cx) {
        println!("FAIL storage: {e:?}");
    }
    println!("files done");
    loop {
        cx.sleep(Duration::from_millis(1000));
    }
}

fn starts(cx: &ThreadCx) -> Result<(), Error> {
    let data = storage::mount!(cx, "data")?;
    let scratch = storage::mount!(cx, "scratch")?;
    note(cx, &data)?;
    note(cx, &scratch)?;
    println!("starts in flash: {}", lines(cx, &data)?);
    println!("starts in RAM: {}", lines(cx, &scratch)?);

    data.copy(cx, "starts.txt", &scratch, "copy.txt")?;
    for entry in scratch.list(cx, "")? {
        let entry = entry?;
        println!("{}, {} bytes", entry.name().unwrap_or("?"), entry.size);
    }
    println!("{} bytes are free in flash", data.space(cx)?);
    Ok(())
}

fn note(cx: &ThreadCx, disk: &Files) -> Result<(), Error> {
    let mut file = disk.open(cx, "starts.txt", Open::Append)?;
    file.write(b"started\n")?;
    file.close()
}

fn lines(cx: &ThreadCx, disk: &Files) -> Result<usize, Error> {
    let mut file = disk.open(cx, "starts.txt", Open::Read)?;
    let (mut buf, mut lines) = ([0; 32], 0);
    loop {
        let length = file.read(&mut buf)?;
        if length == 0 {
            file.close()?;
            return Ok(lines);
        }
        lines += buf[..length].iter().filter(|b| **b == b'\n').count();
    }
}
