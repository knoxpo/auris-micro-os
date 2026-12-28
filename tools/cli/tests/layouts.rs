//! The bootloader writes a program in recovery, the kernel stores crash records, and `auris inspect
//! crashes` reads them. All three take their places from the same layouts. This runs the first two in
//! each of them, on simulated flash.

#[path = "../../../crates/boot/tests/sim/mod.rs"]
#[allow(dead_code, reason = "no power cuts here")]
mod sim;

use auris_boot::{
    ImageRecord, Slot, crc32,
    recovery::{Next, PART, Recovery, Reply, Request, next},
};
use auris_crash::{Area, Kind, Record, Text};
use auris_pack::layout::{ALL, FlashLayout};
use sha2::{Digest, Sha256};
use sim::Sim;

/// Sends a program as long as this layout allows, as `auris ota recover` does.
fn recover(flash: &mut Sim, layout: &FlashLayout) {
    let program: Vec<u8> = (0..layout.program_limit).map(|n| (n >> 5) as u8).collect();
    let mut recovery = Recovery::new(&layout.boot, 1);
    let mut ask = |request: Request| {
        let mut message = Vec::new();
        request.write(&mut |part: &[u8]| message.extend_from_slice(part));
        recovery.answer(flash, request.kind(), &message)
    };
    let image = ImageRecord {
        target: layout.boot.target,
        length: layout.program_limit,
        version: [1, 2, 3],
        sha256: Sha256::digest(&program).into(),
    };
    assert_eq!(ask(Request::Begin(image)), Some(Reply::Good));
    let sector_size = layout.boot.sector_size as usize;
    for (offset, sector) in (0..).step_by(sector_size).zip(program.chunks(sector_size)) {
        let crc = crc32(sector);
        assert_eq!(
            ask(Request::Compare { offset, crc }),
            Some(Reply::Differs),
            "{}",
            layout.name
        );
        for (at, data) in (offset..).step_by(PART).zip(sector.chunks(PART)) {
            assert_eq!(ask(Request::Part { offset: at, data }), Some(Reply::Good));
        }
    }
    assert_eq!(ask(Request::Finish), Some(Reply::Starts));
}

#[test]
fn recovery_keeps_the_crash_records_and_all_else_that_lasts() {
    for layout in &ALL {
        let part = layout.crash_and_logs;
        // As in `auris-kernel-esp32`.
        let area = Area {
            start: part.start,
            sectors: part.size() / layout.boot.sector_size,
            sector_size: layout.boot.sector_size,
        };
        let mut flash = Sim::new(layout.size as usize);
        flash.data.fill(0x5A);
        // More than there is room for, so every sector was written.
        for n in 0..20 {
            let text = format!("crash {n}");
            let record = Record::new(Kind::Panic, n, Text::new("main"), &text);
            area.store(&mut flash, record).unwrap();
        }
        let before = flash.data.clone();
        assert_eq!(
            next(auris_boot::choose(&mut flash, &layout.boot)),
            Next::Recover
        );
        recover(&mut flash, layout);

        let slot = layout.boot.slot_region(Slot::A);
        let (start, end) = (slot.start as usize, slot.end as usize);
        assert!(flash.data[..start] == before[..start], "{}", layout.name);
        assert!(flash.data[end..] == before[end..], "{}", layout.name);
        assert!(matches!(
            next(auris_boot::choose(&mut flash, &layout.boot)),
            Next::Start(choice) if choice.slot == Slot::A && choice.image.version == [1, 2, 3]
        ));
        let kept: Vec<_> = (0..)
            .map_while(|n| area.nth_latest(&mut flash, n).unwrap())
            .map(|record| record.uptime_us)
            .collect();
        let room = match layout.name {
            "micro" => 16,
            "nano" => 2,
            _ => 4,
        };
        let latest: Vec<u64> = (0..20).rev().take(room).collect();
        assert_eq!(kept, latest, "{}", layout.name);
    }
}
