use auris_link::encode;
use auris_log::{Buffer, Value, Values, next_frame};

use super::*;

const BUILD: [u8; 8] = *b"\x01\x23\x45\x67\x89\xab\xcd\xef";
const OTHER: [u8; 8] = [7; 8];

/// A folder that goes away with the test.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Holds the texts of [`BUILD`].
fn folder(name: &str) -> Folder {
    let folder = env::temp_dir().join(format!("auris-log-{name}-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let text = "auris log texts 1 0123456789abcdef\n\
        0x0000\tinfo\tsrc/main.rs\t7\tstart\n\
        0x0010\twarn\tsrc/a.rs\t31\ttank {} is at {:#x} C, {{{:.2}}}\n";
    fs::write(folder.join(file_name(&BUILD)), text).unwrap();
    Folder(folder)
}

fn decoder(folder: &Folder) -> Decoder {
    Decoder::new(Places::new(folder.0.to_str()).unwrap())
}

fn frame(kind: u8, bytes: &[u8]) -> Vec<u8> {
    encode(&mut [0; 200], kind, 0, |to| to.put(bytes))
        .unwrap_or_else(|_| panic!("too long"))
        .to_vec()
}

fn state(build: [u8; 8], next: u32, first: bool) -> Vec<u8> {
    frame(STATE, &State { build, next, first }.to_bytes())
}

/// The message with this running number, a millisecond after the one before it.
fn message(number: u32, text: u16, values: &[Value]) -> Vec<u8> {
    let mut buffer = Buffer::<256>::new();
    let values = Values::new(values);
    buffer.put(text, u64::from(number) * 1000, values.as_bytes());
    let mut bytes = [0; 115];
    let length = buffer.read(0, &mut bytes).length;
    bytes[1..3].copy_from_slice(&(number as u16).to_le_bytes());
    frame(MESSAGES, &bytes[..length])
}

fn start(number: u32) -> Vec<u8> {
    message(number, 0, &[])
}

/// All that is shown, when the bytes come one by one, and all at once.
fn shown(folder: &Folder, bytes: &[&[u8]]) -> String {
    let bytes = bytes.concat();
    let now = Instant::now();
    let text =
        |parts: Vec<Part>| -> Vec<u8> { parts.into_iter().flat_map(Part::into_bytes).collect() };
    let mut one = decoder(folder);
    let mut alone: Vec<u8> = bytes
        .iter()
        .flat_map(|byte| text(one.take(&[*byte], now)))
        .collect();
    alone.extend(text(one.finish()));
    let mut all = decoder(folder);
    let mut together = text(all.take(&bytes, now));
    together.extend(text(all.finish()));
    assert_eq!(alone, together);
    String::from_utf8_lossy(&together).into_owned()
}

#[test]
fn messages_get_their_texts() {
    let folder = folder("texts");
    let values = [
        Value::Unsigned(2),
        Value::Signed(-61),
        Value::Float(1.5f32.to_bits()),
    ];
    let out = shown(
        &folder,
        &[
            b"hello\r\n",
            &state(BUILD, 0, true),
            &start(0),
            &message(1, 16, &values),
            b"bye\n",
        ],
    );
    assert_eq!(
        out,
        "hello\r\n    0.000000  info   start  (src/main.rs:7)\n    0.001000  warn   tank 2 is at -0x3d C, {1.50}  (src/a.rs:31)\nbye\n"
    );
}

/// Other bytes come out as they went in, whatever they are.
#[test]
fn everything_else_stays() {
    let folder = folder("else");
    let mut seed = 3u32;
    for length in 0..600 {
        let bytes: Vec<u8> = (0..length)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                // Many of those that mean something in a frame.
                match seed >> 28 {
                    0..=3 => 0,
                    4..=7 => 1,
                    _ => (seed >> 20) as u8,
                }
            })
            .collect();
        let mut decoder = decoder(&folder);
        let mut parts = decoder.take(&bytes, Instant::now());
        parts.extend(decoder.finish());
        assert_eq!(
            parts
                .into_iter()
                .flat_map(Part::into_bytes)
                .collect::<Vec<_>>(),
            bytes
        );
    }
    // The frames of updates and of the shell too.
    let foreign = frame(16, b"threads");
    assert_eq!(
        shown(&folder, &[&foreign, &foreign]).as_bytes(),
        String::from_utf8_lossy(&[&foreign[..], &foreign].concat()).as_bytes()
    );
}

#[test]
fn a_line_of_text_stays_whole() {
    let folder = folder("line");
    let out = shown(
        &folder,
        &[&state(BUILD, 0, true), b"one ", &start(0), b"line\ntwo\n"],
    );
    assert_eq!(
        out,
        "one line\n    0.000000  info   start  (src/main.rs:7)\ntwo\n"
    );
    // One that does not end does not hold a message for ever.
    let mut decoder = decoder(&folder);
    let now = Instant::now();
    let bytes = [&state(BUILD, 0, true)[..], b"> ", &start(0)].concat();
    assert_eq!(decoder.take(&bytes, now), [Part::Bytes(b"> ".to_vec())]);
    assert_eq!(decoder.take(b"", now + PATIENCE / 2), []);
    // Also if other messages come all the time.
    assert_eq!(
        decoder.take(&start(1), now + PATIENCE - Duration::from_millis(1)),
        []
    );
    assert_eq!(decoder.take(b"", now + PATIENCE).len(), 3);
    // Whoever is late with reading does not cut a frame in two.
    let (one, two) = (&start(2)[..9], &start(2)[9..]);
    let mut parts = decoder.take(one, now + PATIENCE);
    parts.extend(decoder.take(two, now + PATIENCE * 9));
    assert!(matches!(&parts[..], [Part::Line { .. }]), "{parts:?}");
    let now = now + PATIENCE * 9;
    // The same for a zero that starts no frame.
    assert_eq!(decoder.take(b"\0", now + PATIENCE), []);
    assert_eq!(
        decoder.take(b"", now + PATIENCE * 2),
        [Part::Bytes(vec![0])]
    );
}

#[test]
fn whatever_is_lost_is_counted() {
    let folder = folder("lost");
    let line = |n: u32| format!("    0.{:06}  info   start  (src/main.rs:7)\n", n * 1000);
    let lost = |n: u32| match n {
        1 => "--- 1 log message was lost here ---\n".to_owned(),
        _ => format!("--- {n} log messages were lost here ---\n"),
    };
    // Between two messages, before the first one, and at the end.
    let out = shown(
        &folder,
        &[
            &state(BUILD, 2, true),
            &start(2),
            &start(4),
            &state(BUILD, 18, false),
        ],
    );
    assert_eq!(out, lost(2) + &line(2) + &lost(1) + &line(4) + &lost(13));
    // The state repeats, and nothing was lost.
    let out = shown(
        &folder,
        &[
            &state(BUILD, 0, true),
            &start(0),
            &state(BUILD, 1, false),
            &start(1),
        ],
    );
    assert_eq!(out, line(0) + &line(1));
    // On the cable. The damaged bytes are there too.
    let mut damaged = start(1);
    damaged[9] ^= 0x40;
    let out = shown(
        &folder,
        &[&state(BUILD, 0, true), &start(0), &damaged, &start(2)],
    );
    assert!(
        out.ends_with(&(lost(1) + &line(2))) && out.starts_with(&line(0)),
        "{out}"
    );
    // Whoever comes later has lost nothing, and hears of the build with the next state.
    let out = shown(&folder, &[&start(70), &state(BUILD, 71, false), &start(71)]);
    assert_eq!(out, line(70) + &line(71));
    // More than the short number in a message can say.
    let out = shown(
        &folder,
        &[
            &state(BUILD, 0, true),
            &start(0),
            &state(BUILD, 70_001, false),
        ],
    );
    assert_eq!(out, line(0) + &lost(70_000));
}

/// With the frames as a device makes them, and a gap of any length in the middle.
#[test]
fn a_long_loss_is_counted_once_and_in_its_place() {
    let folder = folder("long");
    for gap in [1, 32_768, 40_000, 65_536, 70_000] {
        let mut buffer = Buffer::<256>::new();
        let mut bytes = Vec::new();
        let mut send = |buffer: &mut Buffer<256>| {
            let mut out = [0; 115];
            while let Some(next) = next_frame(&mut out, BUILD, false, |s, o| buffer.read(s, o)) {
                bytes.extend(frame(next.kind, &out[..next.length]));
                buffer.sent(&next);
            }
        };
        let mut time = 0;
        let mut put = |buffer: &mut Buffer<256>, values: &[u8]| {
            time += 1;
            buffer.put(0, time, values);
        };
        // 23 fit, and no more.
        for _ in 0..23 + gap {
            put(&mut buffer, &[]);
        }
        send(&mut buffer);
        for _ in 0..2 {
            put(&mut buffer, &[]);
        }
        send(&mut buffer);
        let out = shown(&folder, &[&bytes]);
        let lines: Vec<_> = out.lines().collect();
        let lost: Vec<_> = lines
            .iter()
            .enumerate()
            .filter(|(_, line)| line.contains("lost"))
            .collect();
        assert_eq!((lines.len(), lost.len()), (26, 1), "{out}");
        assert_eq!(lost[0].0, 23);
        assert!(lost[0].1.starts_with(&format!("--- {gap} log message")));
    }
}

#[test]
fn a_restart_is_no_loss() {
    let folder = folder("again");
    let seen = shown(
        &folder,
        &[
            &state(BUILD, 0, true),
            &start(0),
            &start(1),
            &state(BUILD, 0, true),
            &start(0),
        ],
    );
    assert!(
        !seen.contains("lost") && seen.matches("start").count() == 3,
        "{seen}"
    );
    // Its first state did not arrive, and it is another program. So nothing is shown with an old text.
    let out = shown(
        &folder,
        &[
            &state(BUILD, 0, true),
            &start(0),
            &start(1),
            &start(0),
            &state(OTHER, 1, false),
        ],
    );
    assert_eq!(out.matches("start").count(), 2, "{out}");
    assert!(out.ends_with("    0.000000  ?      text 0x0000\n"), "{out}");
}

#[test]
fn without_the_right_texts_it_shows_numbers() {
    let folder = folder("numbers");
    let values = [Value::Unsigned(2), Value::Bool(true), Value::Text("a\nb")];
    let bytes = [
        state(OTHER, 0, true),
        message(0, 16, &values),
        state(OTHER, 1, false),
        start(1),
    ]
    .concat();
    let numbers =
        "    0.000000  ?      text 0x0010: 2, true, a\\nb\n    0.001000  ?      text 0x0000\n";
    let out = shown(&folder, &[&bytes]);
    assert!(
        out.starts_with(
            "--- no texts for the log of build 0707070707070707: there is no 0707070707070707.txt"
        ),
        "{out}"
    );
    assert!(out.ends_with(numbers) && out.lines().count() == 3, "{out}");

    // A file with the right name and the texts of another build.
    fs::copy(
        folder.0.join(file_name(&BUILD)),
        folder.0.join(file_name(&OTHER)),
    )
    .unwrap();
    let out = shown(&folder, &[&bytes]);
    assert!(
        out.contains("belongs to another build") && out.ends_with(numbers),
        "{out}"
    );
    let file = folder.0.join(file_name(&BUILD));
    let mut named = Decoder::new(Places::new(file.to_str()).unwrap());
    let parts = named.take(&bytes, Instant::now());
    let Part::Line { text, .. } = &parts[0] else {
        panic!("{parts:?}")
    };
    assert!(text.contains("belongs to another build"), "{text}");

    // Values that do not fit the text, and a number without a text.
    let out = shown(
        &folder,
        &[
            &state(BUILD, 0, true),
            &message(0, 16, &values[..2]),
            &message(1, 5, &[]),
        ],
    );
    assert_eq!(
        out,
        "    0.000000  ?      text 0x0010: 2, true\n    0.001000  ?      text 0x0005\n"
    );
    // The state never comes.
    assert_eq!(
        shown(&folder, &[&start(3)]),
        "    0.003000  ?      text 0x0000\n"
    );
}

#[test]
fn a_wrong_name_is_refused_at_once() {
    let folder = folder("names");
    assert!(Places::new(Some("/no/such/file")).is_err());
    let file = folder.0.join("some.txt");
    fs::write(&file, "text").unwrap();
    let failure = Places::new(file.to_str()).unwrap_err();
    assert!(
        failure.message().contains("does not hold log texts"),
        "{}",
        failure.message()
    );
}

#[test]
fn json_has_the_parts() {
    let folder = folder("json");
    let mut decoder = decoder(&folder);
    let parts = decoder.take(&[state(BUILD, 1, true), start(1)].concat(), Instant::now());
    let [Part::Line { json: lost, .. }, Part::Line { json, .. }] = &parts[..] else {
        panic!("{parts:?}");
    };
    assert_eq!(lost, r#"{"lost":1}"#);
    assert_eq!(
        json,
        r#"{"time_us":1000,"level":"info","text":"start","file":"src/main.rs","line":7}"#
    );
}
