//! The text between `auris-phone` and the bridge, whole, split, cut and damaged. `scripts/mac_phone_test.py` does the
//! same with the Swift side.

use auris_phone::lines::{Bad, FRAME, LONGEST, Lines, Order, Said};

fn said() -> Vec<Said> {
    let all: Vec<u8> = (0..=255).chain(0..=255).collect();
    vec![
        Said::Ready,
        Said::Connected(1),
        Said::Connected(FRAME),
        Said::Written,
        Said::Reply(vec![0]),
        Said::Reply(all),
        Said::Disconnected,
        Said::Failed("the device ended the connection (CBErrorDomain 7)".into()),
        Said::Note(String::new()),
        Said::Done,
        Said::Kept(vec![7; 64]),
    ]
}

/// Reads until the end, in pieces of this size.
fn read(text: &[u8], size: usize) -> Result<Vec<String>, Bad> {
    let (mut lines, mut all) = (Lines::default(), Vec::new());
    for piece in text.chunks(size) {
        lines.put(piece);
        while let Some(line) = lines.next_line()? {
            all.push(line);
        }
    }
    lines.end()?;
    Ok(all)
}

#[test]
fn every_line_comes_back_in_pieces_of_any_size() {
    let text: String = said().iter().map(|said| said.line() + "\n").collect();
    for size in (1..=80).chain([text.len()]) {
        let lines = read(text.as_bytes(), size).unwrap();
        let read: Result<Vec<_>, _> = lines.iter().map(|line| Said::read(line)).collect();
        assert_eq!(read.unwrap(), said(), "in pieces of {size}");
    }
    let orders = [
        Order::Connect,
        Order::Write((0..200).collect()),
        Order::Disconnect,
        Order::Press,
        Order::Hold,
        Order::Ask("press 40".into()),
        Order::Keep(vec![7; 64]),
        Order::Kept,
        Order::Forget,
        Order::Flight(true),
        Order::Flight(false),
    ];
    for order in orders {
        assert_eq!(Order::read(&order.line()), Ok(order));
    }
}

#[test]
fn a_cut_text_is_noticed_at_every_place() {
    let text = "connected 244\nreply 3 800a00\ndisconnected\n";
    for end in 0..text.len() {
        let is_whole = end == 0 || text.as_bytes()[end - 1] == b'\n';
        let read = read(&text.as_bytes()[..end], 4);
        assert_eq!(read.err(), (!is_whole).then_some(Bad::Cut), "after {end}");
    }
}

#[test]
fn a_reply_with_a_lost_a_doubled_or_a_wrong_character_is_no_reply() {
    let line = Said::Reply(vec![0x80, 0x0a, 0xff]).line();
    for at in 0..line.len() {
        let mut lost = line.clone();
        lost.remove(at);
        assert_eq!(Said::read(&lost), Err(Bad::Unknown), "{lost}");
        let mut doubled = line.clone();
        doubled.insert(at, line.as_bytes()[at].into());
        assert_eq!(Said::read(&doubled), Err(Bad::Unknown), "{doubled}");
        for wrong in ["G", "A", " ", "-", "\u{e9}"] {
            let mut other = line.clone();
            other.replace_range(at..=at, wrong);
            if other != line {
                assert_eq!(Said::read(&other), Err(Bad::Unknown), "{other}");
            }
        }
    }
}

#[test]
fn nothing_is_guessed() {
    let wrong = [
        "",
        " ",
        "Ready",
        "ready ",
        " ready",
        "ready 1",
        "connected",
        "connected ",
        "connected 0",
        "connected 513",
        "connected +1",
        "connected 01",
        "connected 1 ",
        "connected 99999999999999999999",
        "reply",
        "reply ",
        "reply 0 ",
        "reply 1",
        "reply 1 ",
        "reply 1 0",
        "reply 2 00",
        "reply 1 0000",
        "reply 1 00 ",
        "reply 1  00",
        "failed",
        "note",
        "connect",
    ];
    for line in wrong {
        assert_eq!(Said::read(line), Err(Bad::Unknown), "{line:?}");
    }
    let too_many = format!("write {} {}", FRAME + 1, "00".repeat(FRAME + 1));
    for line in [
        "",
        "ready",
        "connect ",
        "connect 1",
        "write 1 0g",
        &too_many,
    ] {
        assert_eq!(Order::read(line), Err(Bad::Unknown), "{line:?}");
    }
    for text in [
        &b"rea\0dy\n"[..],
        b"ready\r\n",
        b"note \xc3\xa9\n",
        b"\xff\n",
    ] {
        assert_eq!(read(text, 3), Err(Bad::Unknown), "{text:?}");
    }
}

#[test]
fn a_line_has_a_longest_length() {
    assert!(Said::Reply(vec![0; FRAME]).line().len() <= LONGEST);
    let longest = "x".repeat(LONGEST);
    assert_eq!(
        read(format!("{longest}\n").as_bytes(), 9),
        Ok(vec![longest.clone()])
    );
    assert_eq!(
        read(format!("{longest}x\n").as_bytes(), 5000),
        Err(Bad::TooLong)
    );
    // It does not wait for the end of such a line.
    assert_eq!(read(format!("{longest}x").as_bytes(), 9), Err(Bad::TooLong));
}
