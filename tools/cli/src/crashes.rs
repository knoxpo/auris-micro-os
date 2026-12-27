//! `auris inspect crashes`: reads the crash records from the board. The program on it does not have
//! to run for that, so it works too with one that crashes at every start.

use std::{env, ffi::OsStr, fs, process};

use auris_crash::{Kind, RECORD_LEN, Record, StackUse};
use auris_pack::FlashLayout;

use crate::{
    board, build,
    commands::Options,
    output::{Failure, array, object, string},
    port, project,
};

pub fn run(options: &Options, json: bool) -> Result<String, Failure> {
    let project = project::find(&project::here()?)?;
    let layout = build::layout_of(&project);
    let port = match options.value("--port") {
        None => port::ask(),
        port => port::choose(port),
    }?;
    port::check_free(&port)?;
    let bytes = read(layout, &port)?;
    let records = records(&bytes, layout.boot.sector_size as usize);
    if json {
        return Ok(object(&[
            ("ok", "true".into()),
            ("port", string(&port.display().to_string())),
            ("crashes", array(records.iter().map(to_json))),
        ]));
    }
    if records.is_empty() {
        return Ok(format!(
            "No crash records on the board on {}",
            port.display()
        ));
    }
    let shown: Vec<_> = records.iter().map(to_text).collect();
    Ok(format!(
        "Crashes on the board on {}, the latest first\n\n{}",
        port.display(),
        shown.join("\n\n")
    ))
}

fn read(layout: &FlashLayout, port: &std::path::Path) -> Result<Vec<u8>, Failure> {
    let area = layout.crash_and_logs;
    let file = env::temp_dir().join(format!("auris-crashes-{}.bin", process::id()));
    let (start, size) = (
        format!("{:#x}", area.start),
        format!("{:#x}", area.end - area.start),
    );
    let args = [
        OsStr::new("read-flash"),
        OsStr::new(&start),
        OsStr::new(&size),
        file.as_os_str(),
    ];
    let result = board::run(port, "hard-reset", &args, "Reading the board", |problem| {
        format!(
            "cannot read from the board on {}: {problem}. Check the cable, hold the board's BOOT button if it has one, and try again",
            port.display()
        )
    });
    let bytes = fs::read(&file);
    let _ = fs::remove_file(&file);
    result?;
    bytes.map_err(|e| Failure::failed(format!("cannot read {}: {e}", file.display())))
}

/// The latest first. Each sector holds one record at its start, or none.
fn records(area: &[u8], sector_size: usize) -> Vec<Record> {
    let mut records: Vec<_> = area
        .chunks(sector_size)
        .filter_map(|sector| Record::from_bytes(sector.first_chunk::<RECORD_LEN>()?))
        .collect();
    records.sort_by_key(|record| std::cmp::Reverse(record.sequence));
    records
}

fn reason(kind: Kind) -> &'static str {
    match kind {
        Kind::Panic => "panic",
        Kind::Watchdog => "hang",
        Kind::Deadline => "missed deadline",
        Kind::SelfTest => "failed self-test",
    }
}

fn build_id(record: &Record) -> Option<String> {
    (record.build != [0; 8]).then(|| build::id_text(&record.build))
}

/// What came from the board, without anything that could steer a terminal.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

fn to_text(record: &Record) -> String {
    let mut lines = vec![format!(
        "{}. {} in {:?}, {}",
        record.sequence,
        reason(record.kind),
        clean(record.thread.as_str()),
        match (record.uptime_us, record.kind) {
            (0, _) => "at an unknown time".to_owned(),
            (us, Kind::Watchdog) => format!("later than {:.3} s after the start", seconds(us)),
            (us, _) => format!("{:.3} s after the start", seconds(us)),
        }
    )];
    lines.push(clean(record.message.as_str()));
    if let Some(address) = record.address {
        lines.push(format!("address  {address:#010x}"));
    }
    if let Some(id) = build_id(record) {
        lines.push(format!("build    {id}"));
    }
    let used = |stack: StackUse| format!("{} of {} bytes used", stack.used, stack.size);
    if record.stack.size > 0 {
        lines.push(format!("stack    {}", used(record.stack)));
    }
    let (thread, stack) = record.fullest;
    if stack.size > 0 {
        let thread = clean(thread.as_str());
        lines.push(format!(
            "least room left on the stack of {thread:?}, {}",
            used(stack)
        ));
    }
    lines.join("\n   ")
}

fn seconds(us: u64) -> f64 {
    us as f64 / 1e6
}

fn to_json(record: &Record) -> String {
    let null = || "null".to_owned();
    let stack = |thread: &str, stack: StackUse| {
        if stack.size == 0 {
            return null();
        }
        object(&[
            ("thread", string(thread)),
            ("used_bytes", stack.used.to_string()),
            ("size_bytes", stack.size.to_string()),
        ])
    };
    let thread = record.thread.as_str();
    object(&[
        ("number", record.sequence.to_string()),
        ("reason", string(reason(record.kind))),
        ("thread", string(thread)),
        ("message", string(record.message.as_str())),
        (
            "uptime_us",
            match record.uptime_us {
                0 => null(),
                us => us.to_string(),
            },
        ),
        (
            "address",
            record.address.map_or_else(null, |a| a.to_string()),
        ),
        (
            "build_id",
            build_id(record).map_or_else(null, |id| string(&id)),
        ),
        ("stack", stack(thread, record.stack)),
        (
            "fullest_stack",
            stack(record.fullest.0.as_str(), record.fullest.1),
        ),
    ])
}
