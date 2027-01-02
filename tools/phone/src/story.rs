//! What the phone does with a device that runs the example `connect`, and what it expects. It has the public label code of
//! that example in its source, so it is of no use for any other device.

use std::{
    fs::File,
    io::Read,
    pin::pin,
    task,
    time::{Duration, Instant, SystemTime},
};

use auris_protocol::{
    Message,
    auris::{Ended, Reason, Sync, Take},
};

pub use auris_protocol::auris::Role;

use crate::{
    Link, No, Talk,
    bridge::{Bad, Bridge, Radio},
    known::{Kept, ProofKeys},
    label::{Knows, Number},
};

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
const NAME: &str = "Lamp of the phone";

/// Everything here waits by blocking, so a future is ready at once.
pub fn now<T>(work: impl Future<Output = T>) -> T {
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

/// Proves the right label code to a device that has no owner.
async fn become_owner(bridge: &Bridge, app: &App<'_>) -> Result<Kept, Bad> {
    become_known(bridge, app, Role::Owner).await
}

/// Proves the right label code. The device has to give this role.
async fn become_known(bridge: &Bridge, app: &App<'_>, wanted: Role) -> Result<Kept, Bad> {
    let share = app.label_share(Number(random()?), |_| {}).await;
    let (confirm, shared, device) = share.map_err(|no| app.link.why(no))?;
    ok("the device has shown that it knows the label code");
    let keys = ProofKeys::from_label(&shared);
    // The ID as the proof had it. The story compares what the device says about itself. The key has to be stored before the
    // device hears the last part, or a break right after it would lock the owner out.
    let kept = Kept::from_label(&shared, device);
    bridge.keep(&kept)?;
    let role = app.last_part(&confirm, &keys).await;
    let role = role.map_err(|no| app.link.why(no))?;
    must(
        role == wanted as u8,
        &format!("this phone is the {wanted:?}. The device said so in a sealed message"),
    )?;
    Ok(kept)
}

/// Everything from a device that knows nobody to an owner who has lost the key.
pub async fn story(bridge: &Bridge) -> Result<Kept, Bad> {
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
    let kept = become_owner(bridge, &app).await?;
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
    Ok(kept)
}

/// Tries the right code while the device has to wait. Gives how long it says that this takes, in milliseconds.
async fn blocked(app: &App<'_>) -> Result<u32, Bad> {
    match app.label_share(Number(random()?), |_| {}).await {
        Err(No::Refused(reason, wait)) if reason == Reason::Blocked as u8 => {
            ok(&format!(
                "the right code: refused with Blocked, for {wait} ms"
            ));
            Ok(wait)
        }
        Err(no) => Err(format!("the right code: {}", app.link.why(no))),
        Ok(_) => Err("the device takes a code, although it has to wait".into()),
    }
}

/// Ten wrong codes in a row, and the wait after them, also over a restart. At the end, this phone is the owner.
/// A simulated device cannot start again, so there it ends with the wait.
pub async fn codes(bridge: &Bridge) -> Result<(), Bad> {
    /// For each press of the button, in a row, and the first wait: the rules of `crates/pairing`.
    const TRIES: usize = 3;
    const IN_A_ROW: usize = 10;
    const WAIT: Duration = Duration::from_secs(60);
    println!("\n1. Ten wrong codes in one connection");
    ok(bridge.hold()?);
    let (app, role) = connect(bridge, true).await?;
    let welcome = Instant::now();
    must(
        role == Role::None as u8,
        "the device does not know this phone",
    )?;
    for at in 0..IN_A_ROW {
        if at > 0 && at % TRIES == 0 {
            let got = app.label_share(Number(random()?), |_| {}).await;
            let what = format!("the right code after {at} wrong ones, without a new press");
            refused(&app, got, Reason::Closed, &what)?;
            bridge.press_for_proof(welcome)?;
        }
        let wrong = keys_of(WRONG);
        let share = app.label_share(Number(random()?), |knows| {
            (knows.w0, knows.w1) = (wrong.w0, wrong.w1);
        });
        match share.await {
            Err(No::Wrong) => {}
            Err(no) => return Err(format!("wrong code {}: {}", at + 1, app.link.why(no))),
            Ok(_) => return Err("a wrong code fits".into()),
        }
        let got = app.prove(&[2; 33]).await;
        refused(
            &app,
            got,
            Reason::NotProved,
            &format!("wrong code {}", at + 1),
        )?;
    }

    println!("\n2. The device has to wait");
    blocked(&app).await?;
    bridge.press_for_proof(welcome)?;
    ok("somebody has pressed the button again");
    let mut left = blocked(&app).await?;
    must(
        u128::from(left) <= WAIT.as_millis(),
        "the wait is not longer than a minute",
    )?;
    let got = app.ask(1, 2, &[]).await;
    refused(
        &app,
        got,
        Reason::NotProved,
        "asking who the device is, without a proof",
    )?;
    let got = app.ask(0x40, 1, &[50, 0, 0]).await;
    refused(
        &app,
        got,
        Reason::NotProved,
        "a command for the light, without a proof",
    )?;
    if !bridge.can_restart() {
        return bridge.leave(app.link);
    }
    // So the rest of the old wait and a new one differ.
    while left > 40_000 && welcome.elapsed().as_secs() < 50 {
        std::thread::sleep(Duration::from_secs(2));
        left = blocked(&app).await?;
    }

    println!("\n3. A restart in the middle of the wait");
    let old_end = Instant::now() + Duration::from_millis(left.into());
    bridge.restart(app.link)?;
    let started = Instant::now();
    // The device keeps no Bluetooth keys of a phone without a proof, and the phone still has some.
    bridge.forget()?;
    let (app, _) = connect(bridge, true).await?;
    let welcome = Instant::now();
    if started.elapsed() + Duration::from_secs(2) >= WAIT {
        return Err(
            "it took too long until the phone was back, so the wait was over. Try again".into(),
        );
    }
    let left = Duration::from_millis(blocked(&app).await?.into());
    must(
        Instant::now() + left > old_end + Duration::from_secs(5)
            && started.elapsed() + left + Duration::from_secs(5) > WAIT,
        "the whole wait has started again",
    )?;

    println!("\n4. The right code after the wait");
    std::thread::sleep(left + Duration::from_secs(1));
    bridge.press_for_proof(welcome)?;
    become_owner(bridge, &app).await?;
    bridge.leave(app.link)?;
    ok("the phone has left");
    Ok(())
}

async fn join(bridge: &Bridge) -> Result<(App<'_>, Kept), Bad> {
    bridge.forget()?;
    let (app, role) = connect(bridge, true).await?;
    must(
        role == Role::None as u8,
        "the device does not know this phone",
    )?;
    let kept = become_known(bridge, &app, Role::User).await?;
    Ok((app, kept))
}

/// A second phone at a device that has an owner. It becomes a user, and may do nothing that is for the owner.
/// The phones on the device stay.
pub async fn user(bridge: &Bridge) -> Result<(), Bad> {
    println!("\n1. A new phone, and the right label code");
    let (app, kept) = join(bridge).await?;

    println!("\n2. What only the owner may do");
    let before = read(&app).await?;
    ok("a user may ask who the device is");
    let named = [&[NAME.len() as u8 + 1], NAME.as_bytes(), b"2"].concat();
    let got = app.ask(1, 3, &named).await;
    refused(&app, got, Reason::NotAllowed, "giving the device a name")?;
    let got = app.ask(1, 4, &[]).await;
    refused(
        &app,
        got,
        Reason::NotAllowed,
        "removing all other phones, also the owner",
    )?;
    must(
        read(&app).await?.name == before.name,
        "the name has not changed",
    )?;
    bridge.leave(app.link)?;

    println!("\n3. The light as a user");
    light_as(bridge, &kept, Role::User).await?;
    late(bridge).await
}

/// The owner removes all other phones, and is still the owner.
pub async fn others(bridge: &Bridge, kept: &Kept) -> Result<(), Bad> {
    println!("\nThe owner removes all other phones");
    let mut session = come_back(bridge, kept, Role::Owner, Seen::default(), 0).await?;
    let got = session.ask(1, 4, &[]).await?;
    must(got.is_ok(), "the device has removed them")?;
    bridge.leave(session.app.link)?;
    light(bridge, kept).await
}

/// A factory reset, and then the phone comes with the key from before. Its Bluetooth keys are new, so the device can only
/// refuse because of the proof. At the end, this phone is the owner again, with a new key.
pub async fn reset(bridge: &Bridge, old: &Kept) -> Result<(), Bad> {
    println!("\nA known phone after a factory reset");
    ok(bridge.hold()?);
    let (app, role) = connect(bridge, true).await?;
    let welcome = Instant::now();
    must(
        role == Role::None as u8,
        "the device does not know this phone any more",
    )?;
    // The answer looks the same for every key, so that nobody learns which phones the device knows.
    let sure = app.phone_key_share(old, random()?).await;
    let sure = sure.map_err(|no| app.link.why(no))?;
    must(
        sure.is_none(),
        "the app sees from the answer that the device does not have the key from before",
    )?;
    let got = app.prove(&[0x11; 33]).await;
    refused(
        &app,
        got,
        Reason::NotProved,
        "an app that goes on all the same",
    )?;
    let got = app.ask(1, 2, &[]).await;
    refused(
        &app,
        got,
        Reason::NotProved,
        "asking who the device is, after that",
    )?;
    bridge.press_for_proof(welcome)?;
    become_owner(bridge, &app).await?;
    must(
        read(&app).await?.name.is_empty(),
        "the name from before is gone",
    )?;
    bridge.leave(app.link)?;
    Ok(())
}

/// The right code more than a minute after the button. The device knows this phone, which may connect at any time, so
/// only the button can be the reason.
pub async fn late(bridge: &Bridge) -> Result<(), Bad> {
    println!("\nThe right code, more than 60 seconds after the button");
    bridge.press()?;
    let pressed = Instant::now();
    // A connection without a proof may take a minute too, so it has to begin later than that of the button.
    std::thread::sleep(Duration::from_secs(20));
    let (app, _) = connect(bridge, false).await?;
    std::thread::sleep(Duration::from_secs(63).saturating_sub(pressed.elapsed()));
    let got = app.label_share(Number(random()?), |_| {}).await;
    let what = format!(
        "the right code {} seconds after the button",
        pressed.elapsed().as_secs()
    );
    refused(&app, got, Reason::Closed, &what)?;
    bridge.leave(app.link)?;
    ok("the phone has left");
    Ok(())
}

/// What the app keeps of the state, as long as it runs.
#[derive(Clone, Copy, Default)]
struct Seen {
    start: u32,
    revision: u32,
    /// The mode and the level.
    light: [u8; 2],
}

const OFF: [u8; 2] = [0, 0];

/// A connection after the proof. The device may say something at any time in it.
struct Session<'a> {
    app: App<'a>,
    seen: Seen,
    /// How many records came.
    records: u32,
    /// The device has said that the lease is over.
    lease_ended: bool,
}

impl<'a> Session<'a> {
    fn why(&self, no: No) -> Bad {
        self.app.link.why(no)
    }

    /// The next message, if it is an answer. What the device says by itself is kept here.
    async fn hear(&mut self) -> Result<Option<Vec<u8>>, Bad> {
        let message = self.app.message().await.map_err(|no| self.why(no))?;
        match message[..] {
            [0x41, 129, 0, 0, a, b, c, d, mode, level] => {
                self.seen.revision = u32::from_le_bytes([a, b, c, d]);
                self.seen.light = [mode, level];
                self.records += 1;
                Ok(None)
            }
            [Ended::GROUP, Ended::KIND, 0, 0, messages::LEASE_LIGHT] => {
                self.lease_ended = true;
                Ok(None)
            }
            [_, _, 0, 0, ..] => {
                Err("the device says something that the example does not have".into())
            }
            _ => Ok(Some(message)),
        }
    }

    /// Writes a request, and gives its number and its frames.
    async fn send(&self, group: u8, kind: u8, fields: &[u8]) -> Result<(u16, Vec<Vec<u8>>), Bad> {
        let request = self.app.request(group, kind, fields);
        let (number, frames) = request.map_err(|no| self.why(no))?;
        for frame in &frames {
            self.app
                .link
                .write(frame)
                .await
                .map_err(|no| self.why(no))?;
        }
        Ok((number, frames))
    }

    /// The fields of the answer, or the reason of a refusal.
    async fn ask(
        &mut self,
        group: u8,
        kind: u8,
        fields: &[u8],
    ) -> Result<Result<Vec<u8>, u8>, Bad> {
        let (number, _) = self.send(group, kind, fields).await?;
        loop {
            let heard = self.hear().await;
            let heard = heard.map_err(|why| format!("{why}, after request {group}/{kind}"))?;
            let Some(message) = heard else {
                continue;
            };
            if message[0] != group || message[2..4] != number.to_le_bytes() {
                return Err("an answer that nobody waits for".into());
            }
            return match message[1] {
                255 => message
                    .get(4)
                    .copied()
                    .map(Err)
                    .ok_or("an empty refusal".into()),
                _ => Ok(Ok(message[4..].into())),
            };
        }
    }

    /// Asks for the state. Gives how many records came for that.
    async fn sync(&mut self) -> Result<u32, Bad> {
        self.records = 0;
        let fields = [self.seen.start, self.seen.revision]
            .map(u32::to_le_bytes)
            .concat();
        let answer = self.ask(Sync::GROUP, Sync::KIND, &fields).await?;
        let Ok(&[a, b, c, d, e, f, g, h]) = answer.as_deref() else {
            return Err(format!("no state: {answer:?}"));
        };
        self.seen.start = u32::from_le_bytes([a, b, c, d]);
        self.seen.revision = self.seen.revision.max(u32::from_le_bytes([e, f, g, h]));
        Ok(self.records)
    }

    async fn take(&mut self, ms: u16) -> Result<(), Bad> {
        let is_given = self.try_take(ms).await?;
        is_given
            .then_some(())
            .ok_or("another phone has the lease".into())
    }

    /// Says whether this phone has the lease. If another one has it, this phone is the next.
    async fn try_take(&mut self, ms: u16) -> Result<bool, Bad> {
        let [low, high] = ms.to_le_bytes();
        let scope = messages::LEASE_LIGHT;
        let answer = self
            .ask(Take::GROUP, Take::KIND, &[scope, low, high])
            .await?;
        self.lease_ended = false;
        match answer.as_deref() {
            Ok(&[given, low, high]) if given == scope && u16::from_le_bytes([low, high]) == ms => {
                Ok(true)
            }
            Err(&no) if no == Reason::LeaseTaken as u8 || no == Reason::Busy as u8 => Ok(false),
            other => Err(format!("the lease was not given for {ms} ms: {other:?}")),
        }
    }

    /// Switches the light on, and waits until the state says so too.
    async fn light(&mut self, level: u8) -> Result<(), Bad> {
        let answer = self.ask(0x40, 1, &[level, 0, 0]).await?;
        if answer != Ok(vec![]) {
            return Err(format!("the light was not set: {answer:?}"));
        }
        while self.seen.light != [1, level] {
            if self.hear().await?.is_some() {
                return Err("an answer that nobody waits for".into());
            }
        }
        Ok(())
    }
}

/// The phone comes back with its key. Before its proof, it asks for something, which has to be refused.
async fn come_back<'a>(
    bridge: &'a Bridge,
    kept: &Kept,
    wanted: Role,
    seen: Seen,
    at: usize,
) -> Result<Session<'a>, Bad> {
    let (app, role) = connect(bridge, false).await?;
    if role != wanted as u8 {
        return Err("the device does not know the phone by its Bluetooth keys".into());
    }
    let requests: [(u8, u8, &[u8]); 5] = [
        (1, 2, &[]),
        (Sync::GROUP, Sync::KIND, &[0; 8]),
        (Take::GROUP, Take::KIND, &[messages::LEASE_LIGHT, 0xE8, 3]),
        (0x40, 1, &[50, 0, 0]),
        (1, 3, b"\x01x"),
    ];
    let (group, kind, fields) = requests[at % requests.len()];
    let got = app.ask(group, kind, fields).await;
    refused(&app, got, Reason::NotProved, "a request without a proof")?;
    let sure = app.phone_key_share(kept, random()?).await;
    let sure = sure.map_err(|error| app.link.why(error))?;
    let sure = sure.ok_or("the device does not have the key of this phone")?;
    let role = app.last_part(&sure.second_prove, &sure.keys()).await;
    let role =
        role.map_err(|no| format!("{}, after the last part of the proof", app.link.why(no)))?;
    if role != wanted as u8 || sure.role != role {
        return Err(format!("the phone is not the {wanted:?} any more"));
    }
    Ok(Session {
        app,
        seen,
        records: 0,
        lease_ended: false,
    })
}

/// A phone that has its key from an earlier start of the app, the state, and the light with its lease.
pub async fn light(bridge: &Bridge, kept: &Kept) -> Result<(), Bad> {
    light_as(bridge, kept, Role::Owner).await
}

async fn light_as(bridge: &Bridge, kept: &Kept, role: Role) -> Result<(), Bad> {
    println!("\nThe phone comes back with its stored key");
    let mut session = come_back(bridge, kept, role, Seen::default(), 0).await?;
    ok(&format!(
        "both have shown the stored key, and the phone is the {role:?}"
    ));
    let told = read(&session.app).await?;
    must(
        told.id == kept.device,
        "the device has the ID that was stored with the key",
    )?;
    must(
        session.sync().await? == 1 && session.seen.light == OFF,
        "the phone has the whole state, and the light is off",
    )?;
    let got = session.ask(0x40, 1, &[50, 0, 0]).await?;
    must(
        got == Err(Reason::NeedsLease as u8),
        "without the lease, the light cannot be changed",
    )?;
    session.take(10_000).await?;
    session.light(50).await?;
    ok("with the lease, the light is at 50%, and the state says so");
    session.take(1_000).await?;
    // It asks meanwhile, because the clock of a simulated device stands still without that.
    let waits = Instant::now();
    while !session.lease_ended || session.seen.light != OFF {
        if waits.elapsed().as_secs() >= 5 {
            return Err("the lease does not end by itself".into());
        }
        let told = session.ask(1, 2, &[]).await?;
        told.map_err(|reason| format!("the device refused with {reason}"))?;
    }
    ok("the lease has ended by itself after a second, and the light went off");
    session.take(10_000).await?;
    session.light(80).await?;
    let before = session.seen;
    bridge.leave(session.app.link)?;
    ok("the phone has left while the light was at 80%");
    let mut session = come_back(bridge, kept, role, before, 1).await?;
    let records = session.sync().await?;
    must(
        session.seen.start == before.start && records == 1 && session.seen.light == OFF,
        "the light is off, and only that came as a change",
    )?;
    bridge.leave(session.app.link)?;
    Ok(())
}

/// How a connection breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Break {
    /// The phone leaves, and a command is on its way.
    Command,
    /// The device ends it, because an old message comes again. The command before it has no answer yet.
    Replay,
    /// The phone leaves, and the state is on its way.
    Sync,
    /// The phone leaves in the middle of its proof.
    Proof,
    /// The phone leaves, and nothing has changed.
    Quiet,
    /// The device starts again, with the light on.
    Restart,
    /// Somebody carries the phone out of reach, with the light on.
    Away,
    /// Flight mode, with the light on.
    Flight,
}

/// They take turns. In six of eight, something is being sent or changed. The restart is the last, for [`steady`].
const BREAKS: [Break; 8] = [
    Break::Command,
    Break::Replay,
    Break::Sync,
    Break::Replay,
    Break::Proof,
    Break::Quiet,
    Break::Command,
    Break::Restart,
];

/// Breaks the connection again and again, and compares the state after each time.
/// The radio out of reach is **not** among the ways, because no program can carry the phone away: [`away`].
pub async fn breaks(bridge: &Bridge, kept: &Kept, times: usize) -> Result<(), Bad> {
    break_by(bridge, kept, Role::Owner, times, &BREAKS).await
}

/// The same without a restart of the device, so that a small loss of memory at each break adds up.
pub async fn steady(bridge: &Bridge, kept: &Kept, times: usize) -> Result<(), Bad> {
    break_by(bridge, kept, Role::Owner, times, &BREAKS[..7]).await
}

/// The same, but each time somebody carries the phone out of reach and back.
pub async fn away(bridge: &Bridge, kept: &Kept, times: usize) -> Result<(), Bad> {
    break_by(bridge, kept, Role::Owner, times, &[Break::Away]).await
}

/// The same with flight mode.
pub async fn flight(bridge: &Bridge, kept: &Kept, times: usize) -> Result<(), Bad> {
    break_by(bridge, kept, Role::Owner, times, &[Break::Flight]).await
}

/// A second phone joins as a user, and leaves. Gives its key.
pub async fn joined(bridge: &Bridge) -> Result<Kept, Bad> {
    println!("\nA new phone, and the right label code");
    let (app, kept) = join(bridge).await?;
    bridge.leave(app.link)?;
    Ok(kept)
}

/// The turns of the other phone, as this one sees them in the state.
struct Other {
    level: u8,
    turns: u32,
    /// When its light was on for the first and for the last time.
    first: Option<Instant>,
    last: Instant,
}

/// One of two phones that are connected at once, for so many seconds. The other one runs the same with the other role, in
/// a program of its own, and they meet only at the lamp. They switch the light on in turns. In every tenth turn, this
/// phone leaves with its light on and comes back.
pub async fn together(bridge: &Bridge, kept: &Kept, role: Role, seconds: usize) -> Result<(), Bad> {
    const LEASE_MS: u16 = 2_000;
    const PAUSE: Duration = Duration::from_millis(200);
    /// So long the other phone may need to come, and to come back.
    const COMES: Duration = Duration::from_secs(180);
    const BACK: Duration = Duration::from_secs(90);
    println!("\nTwo phones at once, for {seconds} seconds. This one is the {role:?}");
    // The owner has even levels and the user odd ones, so each sees whose light it is.
    let odd = role as u8 % 2;
    let started = Instant::now();
    let mut other = Other {
        level: 0,
        turns: 0,
        first: None,
        last: started,
    };
    let (mut turns, mut breaks) = (0, 0);
    let mut session = come_back(bridge, kept, role, Seen::default(), 0).await?;
    session.sync().await?;
    loop {
        let is_given = session.try_take(LEASE_MS).await?;
        let [mode, level] = session.seen.light;
        if mode != 0 && level % 2 != odd {
            other.last = Instant::now();
            other.first.get_or_insert(other.last);
            other.turns += u32::from(level != other.level);
            other.level = level;
        }
        match other.first {
            None if started.elapsed() > COMES => return Err("the other phone did not come".into()),
            // Only what happens with both counts.
            None => turns = 0,
            Some(first) => {
                let left = Duration::from_secs(seconds as u64).saturating_sub(first.elapsed());
                if left.is_zero() {
                    break;
                }
                if other.last.elapsed() > BACK && left > BACK {
                    return Err(format!(
                        "the other phone is gone for {} seconds",
                        BACK.as_secs()
                    ));
                }
            }
        }
        if !is_given {
            std::thread::sleep(PAUSE);
            continue;
        }
        session.sync().await?;
        if session.seen.light != OFF {
            return Err("the light of the last turn was still on at the start of a new one".into());
        }
        let level = 2 + 2 * (turns % 49) as u8 - odd;
        session.light(level).await?;
        turns += 1;
        // The third, so that a short test has one too.
        if other.first.is_some() && turns % 10 == 3 {
            let before = session.seen;
            bridge.break_off(session.app.link)?;
            session = come_back(bridge, kept, role, before, breaks).await?;
            let records = session.sync().await?;
            if session.seen.start != before.start
                || records == 0
                || session.seen.light == [1, level]
            {
                return Err("the state is wrong after a break with the light on".into());
            }
            breaks += 1;
            println!("ok   break {breaks}: back beside the other phone, and the own light is off");
            continue;
        }
        let waits = Instant::now();
        while !session.lease_ended || session.seen.light == [1, level] {
            if waits.elapsed().as_secs() >= 10 {
                return Err("the lease does not end by itself".into());
            }
            std::thread::sleep(PAUSE);
            let told = session.ask(1, 2, &[]).await?;
            told.map_err(|reason| format!("the device refused with {reason}"))?;
        }
    }
    // The state may change at any time, so what still comes does not count.
    bridge.break_off(session.app.link)?;
    println!(
        "     turns of this phone: {turns}, of the other one: {}, breaks with the light on: {breaks}",
        other.turns
    );
    // While one is away, the other one goes on.
    must(
        breaks > 0 && other.turns >= turns / 2 && turns >= other.turns / 2,
        "both phones had turns, and the light was off before each",
    )
}

/// A second phone joins as a user, and flight mode ends its connection. Gives its key, for [`user_back`].
pub async fn user_flight(bridge: &Bridge) -> Result<Kept, Bad> {
    let kept = joined(bridge).await?;
    break_by(bridge, &kept, Role::User, 1, &[Break::Flight]).await?;
    Ok(kept)
}

/// The same phone after its own restart.
pub async fn user_back(bridge: &Bridge, kept: &Kept) -> Result<(), Bad> {
    light_as(bridge, kept, Role::User).await
}

/// One connection for so many seconds. Like an app that shows something live, the phone asks the device once in a second.
/// It asks nothing of a person or a computer, so the app can be alone in the background.
///
/// After its result, the app stays connected for `more` seconds. A locked iPhone sleeps without a connection, and then
/// nobody can get the log.
pub async fn stay(
    bridge: &Bridge,
    kept: &Kept,
    role: Role,
    seconds: usize,
    more: usize,
) -> Result<(), Bad> {
    println!("\nOne connection for {seconds} seconds");
    let mut session = come_back(bridge, kept, role, Seen::default(), 0).await?;
    session.sync().await?;
    // `Instant` stands still while an iPhone sleeps. If somebody sets the clock back, this starts again at 0.
    let since = |time: SystemTime| time.elapsed().unwrap_or_default();
    let started = SystemTime::now();
    let (mut last, mut longest) = (started, Duration::ZERO);
    let (mut answers, mut minutes) = (0, 0);
    let mut is_done = false;
    while since(started).as_secs() < (seconds + more) as u64 {
        let told = session.ask(1, 2, &[]).await.map_err(|why| {
            let lasted = since(started).as_secs();
            format!("{why}. The connection had lasted {lasted} seconds, with {answers} answers")
        })?;
        told.map_err(|reason| format!("the device refused with {reason}"))?;
        answers += 1;
        longest = longest.max(since(last));
        last = SystemTime::now();
        let minute = since(started).as_secs() / 60;
        if minute > minutes {
            minutes = minute;
            println!(
                "     {minutes} min: {answers} answers, at most {} ms from one to the next",
                longest.as_millis()
            );
        }
        if !is_done && since(started).as_secs() >= seconds as u64 {
            is_done = true;
            ok(&format!(
                "it has lasted {seconds} seconds, with {answers} answers and at most {} ms from one to the next",
                longest.as_millis()
            ));
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    bridge.break_off_alone(session.app.link)
}

async fn break_by(
    bridge: &Bridge,
    kept: &Kept,
    role: Role,
    times: usize,
    ways: &[Break],
) -> Result<(), Bad> {
    let mut seen = Seen::default();
    // How many records the next sync has to bring.
    let mut expected = 1;
    let mut started_again = true;
    let mut counts = [0; 8];
    for at in 0..=times {
        let started = Instant::now();
        let mut session = come_back(bridge, kept, role, seen, at).await?;
        let records = session.sync().await?;
        if records != expected {
            return Err(format!(
                "{records} records came, and it had to be {expected}"
            ));
        }
        if session.seen.light != OFF {
            return Err("the light is on, although the lease ended with the connection".into());
        }
        if started_again == (session.seen.start == seen.start) {
            return Err(format!(
                "the start number is wrong. The device started again: {started_again}"
            ));
        }
        if at == times {
            bridge.leave(session.app.link)?;
            break;
        }
        let way = match ways[at % ways.len()] {
            Break::Restart if !bridge.can_restart() => Break::Quiet,
            way => way,
        };
        // Another level each time, so the log of the board shows if one was done twice.
        let level = 1 + (at % 99) as u8;
        (expected, started_again) = (1, way == Break::Restart);
        match way {
            Break::Quiet => expected = 0,
            Break::Proof => {
                bridge.leave(session.app.link)?;
                let (app, _) = connect(bridge, false).await?;
                let sure = app.phone_key_share(kept, random()?).await;
                sure.map_err(|error| app.link.why(error))?;
                seen = session.seen;
                expected = 0;
                bridge.break_off(app.link)?;
                counts[way as usize] += 1;
                say_break(at, times, way, started);
                continue;
            }
            _ => {
                session.take(10_000).await?;
                session.light(level).await?;
            }
        }
        seen = session.seen;
        match way {
            Break::Quiet => bridge.leave(session.app.link)?,
            Break::Restart => bridge.restart(session.app.link)?,
            Break::Away => bridge.away(session.app.link)?,
            Break::Flight => bridge.flight(session.app.link)?,
            Break::Replay => {
                let (_, frames) = session.send(0x40, 1, &[level + 1, 0, 0]).await?;
                for frame in frames {
                    bridge.throw(frame)?;
                }
                bridge.ended(session.app.link)?;
            }
            Break::Sync | Break::Command => {
                let (group, kind, fields) = match way {
                    Break::Sync => (Sync::GROUP, Sync::KIND, vec![0; 8]),
                    _ => (0x40, 1, vec![level + 1, 0, 0]),
                };
                let request = session.app.request(group, kind, &fields);
                let (_, frames) = request.map_err(|no| session.why(no))?;
                for frame in frames {
                    bridge.throw(frame)?;
                }
                bridge.break_off(session.app.link)?;
            }
            Break::Proof => unreachable!("it is done above"),
        }
        counts[way as usize] += 1;
        say_break(at, times, way, started);
    }
    let [command, replay, sync, proof, quiet, restart, away, flight] = counts;
    ok(&format!(
        "{times} breaks: {command} with a command on its way, {replay} by the device after an old message, {sync} in a \
         sync, {proof} in a proof, {quiet} with nothing on its way, {restart} by a restart of the device, {away} out of reach, {flight} by flight mode"
    ));
    Ok(())
}

fn say_break(at: usize, times: usize, way: Break, started: Instant) {
    println!(
        "ok   break {} of {times}: {way:?}, {:.1} s",
        at + 1,
        started.elapsed().as_secs_f32()
    );
}
