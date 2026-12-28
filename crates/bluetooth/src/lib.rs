//! Between a Bluetooth host and the radio driver of a chip.
//!
//! [`Hci`] is a transport of the `bt-hci` package, which the TrouBLE host uses, on top of any
//! [`Link`]. It passes packets on, and does four things that the host leaves out:
//!
//! - Flow control for incoming data. The controller may send only [`BUFFERS`] packets of data that
//!   the host has not read, so a slow host cannot fill the memory of the driver. The controller
//!   makes the other device wait instead.
//! - Random numbers. The host asks the controller for them to make its keys. The answer comes from
//!   [`Link::fill_random`] instead, which fails rather than give a number that could be guessed.
//! - A time for pairing. The host answers whoever asks to pair. Here nobody can start to pair, except
//!   for as long as [`Hci::allow_pairing_until`] says.
//! - A check of messages about values. TrouBLE 0.7.0 panics on one that is too short and on one question
//!   with a long UUID, and accepts a limit for the length of messages that is below the least one of
//!   Bluetooth, even 0.
#![no_std]

use core::{
    cell::{Cell, RefCell},
    fmt,
    future::poll_fn,
    ops::Deref,
    task::{Context, Poll, Waker, ready},
};

use bt_hci::{
    ControllerToHostPacket, FromHciBytes, FromHciBytesError, HostToControllerPacket, WriteHci,
    transport::{Transport, WithIndicator},
};
use embassy_time::Instant;

/// The radio driver of a chip, for a host in one async task or several of one thread. Packets start
/// with their type, as on a serial line.
pub trait Link {
    /// How many connections the controller can hold at once.
    const CONNECTIONS: usize;
    type Packet: Deref<Target = [u8]>;

    /// The next packet from the controller.
    fn poll_receive(&self, cx: &mut Context) -> Poll<Self::Packet>;
    /// Gives a whole packet to the controller. On `Pending`, nothing of it was sent. Several tasks
    /// may wait here at once, and all of them have to be woken.
    fn poll_send(&self, cx: &mut Context, packet: &[u8]) -> Poll<Result<(), Refused>>;
    /// Fills `bytes` with numbers that nobody can guess, or fails.
    fn fill_random(&self, bytes: &mut [u8]) -> Result<(), Refused>;
}

/// The driver could not do it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused;

/// How many packets of data the host may have unread.
pub const BUFFERS: u8 = 8;
/// The most data in one of them. This is the most that Bluetooth LE sends at once.
pub const BUFFER_SIZE: u8 = 251;
/// The longest packet for the controller: its type, a header of 4 bytes, and 255 bytes.
const MAX_PACKET: usize = 260;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The driver did not take a packet.
    Send,
    /// The controller refused to limit incoming data, with this Bluetooth error.
    FlowControl(u8),
    /// The controller sent something that is not a packet.
    Packet,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
impl core::error::Error for Error {}
impl embedded_io::Error for Error {
    fn kind(&self) -> embedded_io::ErrorKind {
        embedded_io::ErrorKind::Other
    }
}
impl From<FromHciBytesError> for Error {
    fn from(_: FromHciBytesError) -> Self {
        Self::Packet
    }
}

// Types of packets, codes of events, and commands.
const COMMAND: u8 = 1;
const DATA: u8 = 2;
const EVENT: u8 = 4;
const COMMAND_COMPLETE: u8 = 0x0E;
const COMMAND_STATUS: u8 = 0x0F;
const RESET: [u8; 2] = 0x0C03_u16.to_le_bytes();
const SET_FLOW_CONTROL: [u8; 2] = 0x0C31_u16.to_le_bytes();
const HOST_BUFFER_SIZE: [u8; 2] = 0x0C33_u16.to_le_bytes();
const HOST_COMPLETED_PACKETS: [u8; 2] = 0x0C35_u16.to_le_bytes();
const RANDOM: [u8; 2] = 0x2018_u16.to_le_bytes();
/// The Bluetooth error "hardware failure".
const HARDWARE_FAILURE: u8 = 3;

/// A transport for the host, on top of a driver. The host gets a reference to it.
pub struct Hci<L> {
    link: L,
    /// The controller accepted the size of our buffers, and still has to be told to respect it.
    must_limit: Cell<bool>,
    /// The connection whose data the host has read, but the controller does not know that yet.
    owed: Cell<Option<[u8; 2]>>,
    /// The other tasks have had a turn since the host read that data.
    gave_way: Cell<bool>,
    credits_refused: Cell<u32>,
    /// How many random numbers the host has asked for and not received.
    random_asked: Cell<u8>,
    pairing_until: Cell<Instant>,
    takes_answers: bool,
    /// The task that reads. It also gives the host its random numbers.
    reader: RefCell<Option<Waker>>,
}

impl<L: Link> Hci<L> {
    pub fn new(link: L) -> Self {
        Self {
            link,
            must_limit: Cell::new(false),
            owed: Cell::new(None),
            gave_way: Cell::new(false),
            credits_refused: Cell::new(0),
            random_asked: Cell::new(0),
            pairing_until: Cell::new(Instant::MIN),
            takes_answers: true,
            reader: RefCell::new(None),
        }
    }

    /// For a device that never asks for the values of others. It drops answers and notifications. The host
    /// would keep up to 8 of them for each connection, even after its end, and nobody would read them.
    /// With two connections, no memory for packets would be left.
    pub fn without_answers(self) -> Self {
        Self {
            takes_answers: false,
            ..self
        }
    }

    /// How often the controller did not accept that a packet was read. It does so for a connection
    /// that has just ended. Anything beyond that would slowly stop the data.
    pub fn credits_refused(&self) -> u32 {
        self.credits_refused.get()
    }

    /// Other devices can start to pair until then. Before the first call, none can. A time in the past
    /// ends it, and [`Instant::MAX`] never does. Pairing that has begun may still finish, and a device
    /// that has paired stays connected.
    pub fn allow_pairing_until(&self, end: Instant) {
        self.pairing_until.set(end);
    }

    fn poll_send(&self, cx: &mut Context, packet: &[u8]) -> Poll<Result<(), Error>> {
        self.link
            .poll_send(cx, packet)
            .map_err(|Refused| Error::Send)
    }

    /// Copies the next packet for the host to `rx`, and returns its length. Nothing gets lost if
    /// the caller gives up in between: what is still to do stays in the cells until it is done.
    fn poll_read(&self, cx: &mut Context, rx: &mut [u8]) -> Poll<Result<usize, Error>> {
        loop {
            // The host asks for a packet after it has finished with the one before.
            if let Some(handle) = self.owed.get() {
                // It passes data on to the program through a short queue, and drops what does not
                // fit. So the program gets a turn after each packet.
                if !self.gave_way.replace(true) {
                    cx.waker().wake_by_ref();
                    return Poll::Pending;
                }
                let mut packet = [COMMAND, 0, 0, 5, 1, 0, 0, 1, 0];
                packet[1..3].copy_from_slice(&HOST_COMPLETED_PACKETS);
                packet[5..7].copy_from_slice(&handle);
                ready!(self.poll_send(cx, &packet))?;
                self.owed.set(None);
            }
            if self.must_limit.get() {
                // Data only. There is no sound over Bluetooth LE here.
                let packet = [COMMAND, SET_FLOW_CONTROL[0], SET_FLOW_CONTROL[1], 1, 1];
                ready!(self.poll_send(cx, &packet))?;
                self.must_limit.set(false);
            }
            if self.random_asked.get() > 0 {
                self.random_asked.update(|asked| asked - 1);
                return Poll::Ready(self.random_answer(rx));
            }

            self.reader.replace(Some(cx.waker().clone()));
            let packet = ready!(self.link.poll_receive(cx));
            let to = rx.get_mut(..packet.len()).ok_or(Error::Packet)?;
            to.copy_from_slice(&packet);
            match (answered(&packet), &*packet) {
                (Some((HOST_BUFFER_SIZE, 0)), _) => self.must_limit.set(true),
                // The host still waits for the answer to its own command, which was this one.
                (Some((SET_FLOW_CONTROL, 0)), [_, COMMAND_COMPLETE, ..]) => {
                    to[4..6].copy_from_slice(&HOST_BUFFER_SIZE);
                    return Poll::Ready(Ok(packet.len()));
                }
                (Some((HOST_BUFFER_SIZE | SET_FLOW_CONTROL, code)), _) => {
                    return Poll::Ready(Err(Error::FlowControl(code)));
                }
                // There is normally no answer to this one, and the host knows nothing of it.
                (Some((HOST_COMPLETED_PACKETS, code)), _) => {
                    self.credits_refused.update(|n| n + u32::from(code != 0));
                }
                (_, &[DATA, low, high, ..]) => {
                    self.owed.set(Some([low, high & 0x0F]));
                    self.gave_way.set(false);
                    if starts_pairing(to) && Instant::now() >= self.pairing_until.get() {
                        refuse_pairing(to);
                    }
                    check_values(to, self.takes_answers);
                    return Poll::Ready(Ok(packet.len()));
                }
                _ => return Poll::Ready(Ok(packet.len())),
            }
        }
    }

    /// What the controller would answer to the host's question for a random number.
    fn random_answer(&self, rx: &mut [u8]) -> Result<usize, Error> {
        let mut number = [0; 8];
        let status = match self.link.fill_random(&mut number) {
            Ok(()) => 0,
            Err(Refused) => HARDWARE_FAILURE,
        };
        let answer = rx.get_mut(..15).ok_or(Error::Packet)?;
        // The 1 allows the host one more command, as this question used up one.
        answer[..7].copy_from_slice(&[
            EVENT,
            COMMAND_COMPLETE,
            12,
            1,
            RANDOM[0],
            RANDOM[1],
            status,
        ]);
        answer[7..].copy_from_slice(&number);
        Ok(15)
    }
}

/// If this is the controller's answer to a command: the command and its result.
fn answered(packet: &[u8]) -> Option<([u8; 2], u8)> {
    match *packet {
        [EVENT, COMMAND_COMPLETE, _, _, low, high, code, ..]
        | [EVENT, COMMAND_STATUS, _, code, _, low, high, ..] => Some(([low, high], code)),
        _ => None,
    }
}

/// What comes before the message in a packet of data: the type, the connection, the length of the packet,
/// the length of the message, and its channel.
const BEFORE_MESSAGE: usize = 9;
/// The channel for pairing, and the length of the message that starts it. Of the messages that a phone
/// sends there, no other is this long.
const PAIRING_REQUEST: [u8; 4] = [7, 0, 6, 0];

/// Whether this goes on with a message from an earlier packet.
fn continues(packet: &[u8]) -> bool {
    packet[2] >> 4 & 3 == 1
}

fn starts_pairing(packet: &[u8]) -> bool {
    !continues(packet) && packet.get(5..BEFORE_MESSAGE) == Some(&PAIRING_REQUEST)
}

/// Turns the request into something that the host does not know, so that the host itself refuses it and
/// changes nothing.
fn refuse_pairing(packet: &mut [u8]) {
    match packet.get_mut(BEFORE_MESSAGE) {
        // A message for pairing that does not exist. The other device gets the answer
        // "command not supported".
        Some(kind) => *kind = 0xFF,
        // The message itself comes in the next packet.
        None => drop_message(packet),
    }
}

/// There is no channel 0, so the host takes neither this packet nor the rest of the message.
fn drop_message(packet: &mut [u8]) {
    packet[7..BEFORE_MESSAGE].fill(0);
}

/// The channel for values.
const VALUES: [u8; 2] = [4, 0];
/// The least limit for the length of a message about values.
const LEAST_LIMIT: u16 = 23;

/// Drops a message about values that the host cannot read without a panic, and raises a limit that is too low.
/// Drops answers too, if nobody takes them.
fn check_values(packet: &mut [u8], takes_answers: bool) {
    if continues(packet) || packet.get(7..BEFORE_MESSAGE) != Some(&VALUES) {
        return;
    }
    let length = u16::from_le_bytes([packet[5], packet[6]]);
    let good = match &mut packet[BEFORE_MESSAGE..] {
        // Everything that the side with the values sends has an odd number.
        [kind, ..] if !takes_answers && *kind % 2 == 1 => false,
        // A request for a limit, or the answer to one. No controller cuts it in two without need.
        [2 | 3, rest @ ..] => match rest {
            [low, high, ..] if length >= 3 => {
                let limit = u16::from_le_bytes([*low, *high]).max(LEAST_LIMIT);
                [*low, *high] = limit.to_le_bytes();
                true
            }
            _ => false,
        },
        // Find groups, such as services, with a long UUID. The host reads one byte behind the end.
        [0x10, ..] if length == 21 => false,
        [kind, ..] => length >= least_length(*kind),
        [] => false,
    };
    if !good {
        drop_message(packet);
    }
}

/// How long a message about values has to be, with the byte for its kind.
fn least_length(kind: u8) -> u16 {
    match kind {
        // Find values of a type.
        0x06 => 7,
        // An error, and find or read in a range, read from a place on, and prepare a write.
        0x01 | 0x04 | 0x08 | 0x0C | 0x10 | 0x16 => 5,
        // Read one value or several, and write with and without an answer.
        0x0A | 0x12 | 0x20 | 0x52 => 3,
        // End a long write.
        0x18 => 2,
        _ => 1,
    }
}

impl<L: Link> embedded_io::ErrorType for &Hci<L> {
    type Error = Error;
}

impl<L: Link> Transport for &Hci<L> {
    async fn read<'a>(&self, rx: &'a mut [u8]) -> Result<ControllerToHostPacket<'a>, Error> {
        let length = poll_fn(|cx| self.poll_read(cx, rx)).await?;
        Ok(ControllerToHostPacket::from_hci_bytes_complete(
            &rx[..length],
        )?)
    }

    async fn write<T: HostToControllerPacket>(&self, packet: &T) -> Result<(), Error> {
        let packet = WithIndicator::new(packet);
        let mut buffer = [0; MAX_PACKET];
        let bytes = buffer.get_mut(..packet.size()).ok_or(Error::Packet)?;
        packet.write_hci(&mut *bytes).map_err(|_| Error::Packet)?;
        if let [COMMAND, low, high, _, settings @ ..] = bytes {
            match [*low, *high] {
                RANDOM => {
                    self.random_asked.update(|asked| asked + 1);
                    if let Some(reader) = self.reader.take() {
                        reader.wake();
                    }
                    return Ok(());
                }
                // The host asks for one packet at a time, and then does not use it. No sound.
                HOST_BUFFER_SIZE => {
                    settings.copy_from_slice(&[BUFFER_SIZE, 0, 0, BUFFERS, 0, 0, 0]);
                }
                RESET => {
                    self.owed.set(None);
                    self.must_limit.set(false);
                    self.random_asked.set(0);
                }
                _ => {}
            }
        }
        poll_fn(|cx| self.poll_send(cx, bytes)).await
    }
}

#[cfg(test)]
mod tests;
