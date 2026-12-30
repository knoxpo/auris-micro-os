//! Plays the phone against a device with the example `connect`. **A test tool, and no app.** It has the public label code
//! of that example in its source, so it is of no use for any other device.
//!
//! `auris-phone <bridge> [arguments]` starts the program that has the radio, and talks with it in [`auris_phone::lines`].
//! It asks for the button BOOT with lines that start with `@`, which `scripts/mac_phone.py` answers.
//! `auris-phone --stand-in <bridge> [arguments]` is for a simulated device, which has the button itself.
//!
//! It keeps its keys only in memory, and prints none.
#![forbid(unsafe_code)]

use std::{fs::File, io::Read, pin::pin, process::ExitCode, task, time::Instant};

use auris_phone::{
    No, Talk,
    known::{Kept, ProofKeys},
    label::{Knows, Number},
};
use auris_protocol::auris::{Reason, Role};

mod bridge;
use bridge::{Bridge, Radio};

/// The messages of the example.
#[rustfmt::skip]
#[allow(dead_code)]
#[path = "../../../crates/protocol/tests/lamp/messages.rs"]
mod messages;

/// Every code here is public, and only for tests.
const LABELS: &str = include_str!("../../cli/tests/label_keys/label_keys.txt");
const RIGHT: &str = "K7RM4XPC";
const WRONG: &str = "K7RM4XPD";
/// What the example says that it is.
const DEVICE: [u8; 16] = *b"test lamp, no ID";
const NAME: &str = "Lamp of the Mac";

/// Something is not as it has to be.
type Bad = String;

fn main() -> ExitCode {
    let mut arguments: Vec<_> = std::env::args().skip(1).collect();
    let stand_in = arguments.first().is_some_and(|first| first == "--stand-in");
    if stand_in {
        arguments.remove(0);
    }
    if arguments.is_empty() {
        eprintln!("usage: auris-phone [--stand-in] <bridge> [arguments]");
        return ExitCode::from(2);
    }
    let result = Bridge::start(&arguments, stand_in).and_then(|bridge| {
        now(story(&bridge))?;
        bridge.end()
    });
    match result {
        Ok(()) if stand_in => println!(
            "phone test done with a STAND-IN and a simulated device, all passed. No radio was used."
        ),
        Ok(()) => println!("phone test done over the radio, all passed"),
        Err(why) => {
            println!("FAIL {why}");
            println!("phone test done, FAILED");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

/// Everything here waits by blocking, so a future is ready at once.
fn now<T>(work: impl Future<Output = T>) -> T {
    let mut cx = task::Context::from_waker(task::Waker::noop());
    match pin!(work).poll(&mut cx) {
        task::Poll::Ready(done) => done,
        task::Poll::Pending => unreachable!("only the bridge is waited for"),
    }
}

fn ok(what: &str) {
    println!("ok   {what}");
}

fn must(is_right: bool, what: &str) -> Result<(), Bad> {
    if !is_right {
        return Err(format!("not so: {what}"));
    }
    ok(what);
    Ok(())
}

/// Numbers that nobody can guess.
fn random() -> Result<[u8; 32], Bad> {
    let mut number = [0; 32];
    let read = File::open("/dev/urandom").and_then(|mut file| file.read_exact(&mut number));
    read.map_err(|error| format!("no random numbers: {error}"))?;
    Ok(number)
}

/// A value of the file with the label keys, for this code and the first salt that it has there.
fn of_label(code: &str, name: &str) -> Vec<u8> {
    let hex = |bytes: &[u8]| -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() };
    let start = format!("code {}", hex(code.as_bytes()));
    let mut lines = LABELS.lines().skip_while(|line| *line != start);
    let value = lines.find_map(|line| line.strip_prefix(name)?.strip_prefix(' '));
    let value = value.expect("the file has this code");
    let byte = |at| u8::from_str_radix(&value[at..at + 2], 16).unwrap();
    (0..value.len()).step_by(2).map(byte).collect()
}

fn keys_of(code: &str) -> Knows {
    Knows::new(of_label(code, "w0"), of_label(code, "w1"))
}

/// The app as it was after this connection.
type App<'a> = Talk<Radio<'a>>;

struct Told {
    id: Vec<u8>,
    product: String,
    name: String,
    firmware: [u16; 3],
}

/// Asks the device who it is.
async fn read(app: &App<'_>) -> Result<Told, Bad> {
    let fields = app.ask(1, 2, &[]).await;
    let fields = fields.map_err(|no| app.link.why(no))?;
    told(&fields).ok_or("the device says in a wrong form who it is".into())
}

fn told(mut fields: &[u8]) -> Option<Told> {
    fn text(fields: &mut &[u8]) -> Option<String> {
        let length = fields.split_off_first()?;
        String::from_utf8(fields.split_off(..usize::from(*length))?.into()).ok()
    }
    let told = Told {
        id: fields.split_off(..16)?.into(),
        product: text(&mut fields)?,
        name: text(&mut fields)?,
        firmware: {
            let (parts, _) = fields.split_off(..6)?.as_chunks();
            std::array::from_fn(|at| u16::from_le_bytes(parts[at]))
        },
    };
    fields.is_empty().then_some(told)
}

/// Connects and says Hello. Gives the role that the device remembers.
async fn connect<'a>(bridge: &'a Bridge, press: bool) -> Result<(App<'a>, u8), Bad> {
    let app = Talk::new(bridge.connect(press)?, keys_of(RIGHT));
    let welcome = app.hello(messages::VERSION).await;
    let welcome = welcome.map_err(|no| app.link.why(no))?;
    let [
        _,
        _,
        _,
        _,
        major,
        minor,
        schema_major,
        schema_minor,
        _,
        _,
        role,
    ] = welcome[..]
    else {
        return Err("Welcome has a wrong length".into());
    };
    if bridge.is_first() {
        ok(&format!(
            "read the versions: Auris Connect {major}.{minor}, and messages of the product {schema_major}.{schema_minor}. This is not sealed yet"
        ));
    }
    Ok((app, role))
}

/// The device has to refuse with this reason.
fn refused<T>(app: &App<'_>, got: Result<T, No>, reason: Reason, what: &str) -> Result<(), Bad> {
    match got {
        Err(No::Refused(got, 0)) if got == reason as u8 => {
            ok(&format!("{what}: refused with {reason:?}"));
            Ok(())
        }
        Err(no) => Err(format!("{what}: {}", app.link.why(no))),
        Ok(_) => Err(format!("{what}: the device did not refuse")),
    }
}

async fn story(bridge: &Bridge) -> Result<(), Bad> {
    let no = |app: &App<'_>, no| app.link.why(no);
    println!("\n1. A device that knows nobody");
    // Whether it has forgotten everything shows only later: this phone can become the owner, and there is no name.
    ok(bridge.hold()?);

    println!("\n2. The first connection, before any proof");
    let (app, role) = connect(bridge, true).await?;
    let welcome = Instant::now();
    must(
        role == Role::None as u8,
        "the device does not know this phone",
    )?;
    let got = app.ask(1, 2, &[]).await;
    refused(
        &app,
        got,
        Reason::NotProved,
        "asking who the device is, without a proof",
    )?;
    let named = [&[NAME.len() as u8], NAME.as_bytes()].concat();
    let got = app.ask(1, 3, &named).await;
    refused(
        &app,
        got,
        Reason::NotProved,
        "giving it a name, without a proof",
    )?;

    println!("\n3. A wrong label code");
    // Before the right one, because a phone that the device knows as its owner may not try a code any more.
    let wrong = keys_of(WRONG);
    let expected = [of_label(RIGHT, "cost"), of_label(RIGHT, "salt")].concat();
    let is_ours = std::cell::Cell::new(false);
    let share = app.label_share(Number(random()?), |knows| {
        is_ours.set(knows.cost_and_salt == expected);
        (knows.w0, knows.w1) = (wrong.w0, wrong.w1);
    });
    let share = share.await;
    if !is_ours.get() && matches!(share, Ok(_) | Err(No::Wrong)) {
        return Err("this device does not have the public label of the example connect".into());
    }
    match share {
        Err(No::Wrong) => ok("the app sees from the answer that the codes differ"),
        Err(other) => return Err(no(&app, other)),
        Ok(_) => return Err("a wrong code fits".into()),
    }
    let got = app.prove(&[2; 33]).await;
    refused(
        &app,
        got,
        Reason::NotProved,
        "an app that goes on all the same",
    )?;

    println!("\n4. The right label code");
    bridge.press_for_proof(welcome)?;
    let number = Number(random()?);
    let share = app.label_share(number, |_| {}).await;
    let (confirm, shared, device) = share.map_err(|error| no(&app, error))?;
    ok("the device has shown that it knows the label code");
    let keys = ProofKeys::from_label(&shared);
    let role = app.last_part(&confirm, &keys).await;
    let role = role.map_err(|error| no(&app, error))?;
    must(
        role == Role::Owner as u8,
        "this phone is the owner. The device said so in a sealed message",
    )?;
    ok("so no older owner was left");

    println!("\n5. Read and write, sealed");
    let told = read(&app).await?;
    must(
        told.id == DEVICE && told.product == "lamp",
        "it is the lamp of the example",
    )?;
    ok(&format!(
        "its firmware is {}",
        told.firmware.map(|part| part.to_string()).join(".")
    ));
    if !told.name.is_empty() {
        return Err(format!(
            "the device still has a name after the reset: {:?}",
            told.name
        ));
    }
    ok("it has no name");
    // The ID as the proof had it. What the device says about itself was compared above.
    let kept = Kept::from_label(&shared, device);
    app.ask(1, 3, &named)
        .await
        .map_err(|error| no(&app, error))?;
    let told = read(&app).await?;
    must(
        told.name == NAME,
        "it has taken a new name, and gives it back",
    )?;
    let got = app.ask(0x40, 1, &[50, 0, 0]).await;
    refused(
        &app,
        got,
        Reason::NeedsLease,
        "a command for the light, without a lease",
    )?;
    bridge.leave(app.link)?;
    ok("the phone has left");

    println!("\n6. The same phone comes back, without the button and without the label");
    let (app, role) = connect(bridge, false).await?;
    must(
        role == Role::Owner as u8,
        "Bluetooth has used the stored keys, so the device knows the phone",
    )?;
    let sure = app.phone_key_share(&kept, random()?).await;
    let sure = sure.map_err(|error| no(&app, error))?;
    let sure = sure.ok_or("the device does not have the key of this phone")?;
    let role = app.last_part(&sure.second_prove, &sure.keys()).await;
    let role = role.map_err(|error| no(&app, error))?;
    let is_owner = role == Role::Owner as u8 && sure.role == role;
    must(
        is_owner,
        "both have shown the key from the first time, and the phone is the owner again",
    )?;
    must(read(&app).await?.name == NAME, "the name is still there")?;
    bridge.leave(app.link)?;
    ok("the phone has left");

    println!("\n7. The owner's app has lost its key, and tries the label code");
    bridge.press()?;
    let (app, role) = connect(bridge, false).await?;
    must(
        role == Role::Owner as u8,
        "the device still knows the phone by its Bluetooth keys",
    )?;
    let got = app.prove(&[0]).await;
    refused(
        &app,
        got,
        Reason::OwnersPlace,
        "the label code for the place of the owner",
    )?;
    bridge.leave(app.link)?;
    println!();
    Ok(())
}
