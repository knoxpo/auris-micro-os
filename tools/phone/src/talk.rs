use std::{
    cell::{Cell, RefCell},
    ops::Deref,
};

use auris_protocol::{Frames, Joiner, MAX_FRAME};
use auris_seal::{Characteristic, Keys, SEALED_MAX, Sealing, Side};

use crate::{
    known::{App, Kept, ProofKeys, Sure, device_in},
    label::{Knows, Number},
};

/// Why the app does not go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum No {
    /// The device said so: the reason, and how many milliseconds to wait.
    Refused(u8, u32),
    /// The connection has gone, or nothing comes any more.
    Silent,
    /// The app has seen something that is not from the device, and ends the connection.
    Wrong,
}

/// A value of the service that tells the app something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    Reply,
    Telemetry,
}

/// Carries frames between the app and one connected device.
#[allow(
    async_fn_in_trait,
    reason = "everything here runs in one thread, so no future has to be Send"
)]
pub trait Link {
    /// The longest frame that it takes.
    fn room(&self) -> usize {
        244
    }
    /// The longest message that the app takes, as it says in Hello.
    fn largest(&self) -> u16 {
        512
    }
    /// Writes a frame, and waits until Bluetooth has confirmed it.
    async fn write(&self, frame: &[u8]) -> Result<(), No>;
    /// The next frame from the device.
    async fn frame(&self) -> Result<(Value, Vec<u8>), No>;
}

/// The messages of one connection, over whatever carries the frames. It writes them by hand, so it can also send wrong
/// ones.
pub struct Talk<L> {
    pub link: L,
    replies: RefCell<Joiner<512>>,
    readings: RefCell<Joiner<512>>,
    pub sealing: RefCell<Option<Sealing>>,
    number: Cell<u16>,
    /// It came, but nobody has looked into it yet.
    next: RefCell<Option<(Value, Vec<u8>)>>,
    pub knows: RefCell<Knows>,
}

impl<L> Deref for Talk<L> {
    type Target = L;
    fn deref(&self) -> &L {
        &self.link
    }
}

impl<L: Link> Talk<L> {
    /// `knows` has the keys of the label code. Hello, Welcome and the salt come from the connection.
    pub fn new(link: L, knows: Knows) -> Self {
        Self {
            link,
            replies: RefCell::new(Joiner::new()),
            readings: RefCell::new(Joiner::new()),
            sealing: RefCell::new(None),
            number: Cell::new(0),
            next: RefCell::default(),
            knows: RefCell::new(knows),
        }
    }

    /// Says Hello for these versions of the product's messages. Gives the whole Welcome, whose last byte is the role that
    /// the device remembers. Nothing proves that role yet.
    pub async fn hello(&self, [major, minor]: [u8; 2]) -> Result<Vec<u8>, No> {
        let [low, high] = self.link.largest().to_le_bytes();
        let hello = [0, 1, 1, 0, 1, 0, major, minor, low, high];
        self.number.set(1);
        self.send(&hello).await?;
        let welcome = self.message().await?;
        if welcome.len() != 11 || welcome[..4] != [0, 0x81, 1, 0] {
            return Err(No::Wrong);
        }
        let mut knows = self.knows.borrow_mut();
        knows.hello = hello.into();
        knows.welcome = welcome.clone();
        Ok(welcome)
    }

    /// Sends a message, sealed if the proof is over.
    pub async fn send(&self, message: &[u8]) -> Result<(), No> {
        for frame in self.frames(message)? {
            self.link.write(&frame).await?;
        }
        Ok(())
    }

    fn frames(&self, message: &[u8]) -> Result<Vec<Vec<u8>>, No> {
        let mut out = [0; SEALED_MAX];
        let room = self.link.room();
        let mut sealing = self.sealing.borrow_mut();
        let frames = match &mut *sealing {
            None => Frames::new(message, room),
            Some(sealing) => {
                let sealed = sealing.seal(Characteristic::Request, message, &mut out);
                Frames::sealed(sealed.map_err(|_| No::Wrong)?, room)
            }
        };
        let mut frames = frames.ok_or(No::Wrong)?;
        let mut all = Vec::new();
        while let Some(frame) = frames.next(&mut [0; MAX_FRAME]) {
            all.push(frame.to_vec());
        }
        Ok(all)
    }

    /// The frames of the next request, and its number. The caller has to send them in this order.
    pub fn request(&self, group: u8, kind: u8, fields: &[u8]) -> Result<(u16, Vec<Vec<u8>>), No> {
        self.number.update(|n| n + 1);
        let [low, high] = self.number.get().to_le_bytes();
        let frames = self.frames(&[&[group, kind, low, high], fields].concat())?;
        Ok((self.number.get(), frames))
    }

    async fn ask_only(&self, group: u8, kind: u8, fields: &[u8]) -> Result<[u8; 2], No> {
        let (number, frames) = self.request(group, kind, fields)?;
        for frame in frames {
            self.link.write(&frame).await?;
        }
        Ok(number.to_le_bytes())
    }

    /// The next whole reply. After the proof, it has to be sealed, and the next one in the order.
    pub async fn message(&self) -> Result<Vec<u8>, No> {
        self.message_on(Value::Reply).await
    }

    async fn frame(&self) -> Result<(Value, Vec<u8>), No> {
        let next = self.next.take();
        match next {
            Some(next) => Ok(next),
            None => self.link.frame().await,
        }
    }

    pub async fn message_on(&self, value: Value) -> Result<Vec<u8>, No> {
        loop {
            let (from, frame) = self.frame().await?;
            let (joiner, on) = match from {
                Value::Reply => (&self.replies, Characteristic::Reply),
                Value::Telemetry => (&self.readings, Characteristic::Telemetry),
            };
            let mut joiner = joiner.borrow_mut();
            if joiner.put(&frame, 0).map_err(|_| No::Wrong)?.is_none() {
                continue;
            }
            let message = joiner.message_mut().ok_or(No::Wrong)?;
            let message = match &mut *self.sealing.borrow_mut() {
                None => message.to_vec(),
                Some(sealing) => sealing.open(on, message).map_err(|_| No::Wrong)?.to_vec(),
            };
            if from == value {
                return Ok(message);
            }
        }
    }

    /// Sends a request, and gives the fields of its reply.
    pub async fn ask(&self, group: u8, kind: u8, fields: &[u8]) -> Result<Vec<u8>, No> {
        let number = self.ask_only(group, kind, fields).await?;
        let reply = self.message().await?;
        if reply.len() < 4 || reply[0] != group || reply[2..4] != number {
            return Err(No::Wrong);
        }
        match reply[1] {
            255 => Err(refusal(&reply)),
            _ => Ok(reply[4..].into()),
        }
    }

    /// Says what the device refused with, as if that were the answer.
    pub async fn asks(&self, group: u8, kind: u8, fields: &[u8]) -> Result<u8, No> {
        match self.ask(group, kind, fields).await {
            Ok(_) => Ok(0),
            Err(No::Refused(reason, _)) => Ok(reason),
            Err(no) => Err(no),
        }
    }

    /// Sends a part of a proof, and gives the next part of the device.
    pub async fn prove(&self, proof: &[u8]) -> Result<Vec<u8>, No> {
        let answer = self.ask(1, 1, &with_length(proof)).await?;
        let Some((length, answer)) = answer.split_first_chunk() else {
            return Err(No::Wrong);
        };
        let is_whole = answer.len() == usize::from(u16::from_le_bytes(*length));
        is_whole.then(|| answer.into()).ok_or(No::Wrong)
    }

    /// The last part of a proof. What comes back is sealed with these keys, and has the role.
    pub async fn last_part(&self, proof: &[u8], keys: &ProofKeys) -> Result<u8, No> {
        let number = self.ask_only(1, 1, &with_length(proof)).await?;
        // A refusal is not sealed, because the device has no keys then.
        let first = self.frame().await?;
        let is_sealed = first.1.first() == Some(&0xC0);
        self.next.replace(Some(first));
        if is_sealed {
            let mut sealing = Sealing::new();
            let half = |key: &[u8; 32]| *key.first_chunk::<16>().unwrap();
            let keys = Keys {
                from_app: &mut half(&keys.to_device),
                from_device: &mut half(&keys.to_app),
            };
            sealing.start(Side::App, keys).map_err(|_| No::Wrong)?;
            self.sealing.replace(Some(sealing));
            self.replies.borrow_mut().only_sealed();
            self.readings.borrow_mut().only_sealed();
        }
        let answer = self.message().await?;
        match answer[..] {
            // The app takes the role only from a sealed message.
            [1, 0x82, a, b, role] if is_sealed && [a, b] == number => Ok(role),
            [1, 255, a, b, ..] if !is_sealed && [a, b] == number => Err(refusal(&answer)),
            _ => Err(No::Wrong),
        }
    }

    /// The label code, up to the point where the app has seen that the device knows it too. Gives the last part of the
    /// proof, the shared key and the ID of the device, which the proof covers. `Wrong` if the two do not have the same code. Then an app stops.
    pub async fn label_share(
        &self,
        number: impl Into<Number>,
        change: impl FnOnce(&mut Knows),
    ) -> Result<(Vec<u8>, [u8; 32], [u8; 16]), No> {
        let number = number.into();
        let first = self.prove(&[0]).await?;
        if first.len() != 20 || first[0] != 0 {
            return Err(No::Wrong);
        }
        let mut knows = self.knows.borrow().clone();
        knows.cost_and_salt = first[1..].into();
        change(&mut knows);
        let answer = self.prove(&knows.share(number)).await?;
        let (confirm, shared) = knows.confirm(number, &answer).ok_or(No::Wrong)?;
        Ok((confirm, shared, device_in(&answer)))
    }

    /// The first half of the proof of a phone that comes back. `None` if the device does not have the key. Then an app
    /// stops.
    pub async fn phone_key_share(&self, kept: &Kept, number: [u8; 32]) -> Result<Option<Sure>, No> {
        let knows = self.knows.borrow().clone();
        let app = App::new(kept, &knows.hello, &knows.welcome, number);
        let answer = self.prove(&app.first_prove()).await?;
        Ok(app.second_prove(&answer))
    }
}

fn with_length(proof: &[u8]) -> Vec<u8> {
    [&(proof.len() as u16).to_le_bytes(), proof].concat()
}

fn refusal(message: &[u8]) -> No {
    match message[4..] {
        [reason, a, b, c, d] => No::Refused(reason, u32::from_le_bytes([a, b, c, d])),
        _ => No::Wrong,
    }
}
