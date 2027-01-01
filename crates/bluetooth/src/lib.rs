//! Between a Bluetooth host and the radio driver of a chip.
//!
//! [`Hci`] is a transport of the `bt-hci` package, which the TrouBLE host uses, on top of any
//! [`Link`]. It passes packets on, and does six things that the host leaves out:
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
//! - For a [device](Hci::for_device), order among several phones that pair and encrypt. TrouBLE 0.7.0 keeps
//!   that in one place for all connections, and one phone could end the host for all of them.
//! - Also for a device, a share of the packets for each phone, and an end for a phone that takes none. The host
//!   has one queue for all phones, and one that takes nothing would stop it for all of them. So that nothing else
//!   fills this queue, each message fits into one packet, and one about settings has only one signal.
#![no_std]

mod packets;
mod pairing;

use core::{
    cell::{Cell, RefCell},
    fmt,
    future::poll_fn,
    ops::Deref,
    task::{Context, Poll, Waker, ready},
};

/// The command that asks how strong the signal of a phone is.
pub use bt_hci::cmd::status::ReadRssi;
pub use bt_hci::param::ConnHandle;
use bt_hci::{
    ControllerToHostPacket, FromHciBytes, FromHciBytesError, HostToControllerPacket, WriteHci,
    transport::{Transport, WithIndicator},
};
use embassy_time::Instant;
pub use packets::LONGEST_HOLD;
pub use pairing::{Claim, End, Heard, MOST_CONNECTIONS};
use pairing::{Go, Pairing, Place, handle};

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
const COMPLETED_PACKETS: u8 = 0x13;
const RESET: [u8; 2] = 0x0C03_u16.to_le_bytes();
const SET_FLOW_CONTROL: [u8; 2] = 0x0C31_u16.to_le_bytes();
const HOST_BUFFER_SIZE: [u8; 2] = 0x0C33_u16.to_le_bytes();
const HOST_COMPLETED_PACKETS: [u8; 2] = 0x0C35_u16.to_le_bytes();
/// How many packets the controller has room for, and how long they can be.
const READ_BUFFER_SIZE: [u8; 2] = 0x2002_u16.to_le_bytes();
const RANDOM: [u8; 2] = 0x2018_u16.to_le_bytes();
/// Forget the phones whose changing address the controller can tell, and do that at all.
const CLEAR_RESOLVING: [u8; 2] = 0x2029_u16.to_le_bytes();
const RESOLVE: [u8; 2] = 0x202D_u16.to_le_bytes();
/// The key for a connection.
const USE_KEY: [u8; 2] = 0x201A_u16.to_le_bytes();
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
    is_device: bool,
    pairing: Pairing,
    /// The task that reads. It also gives the host its random numbers.
    reader: RefCell<Option<Waker>>,
    /// The host waits until the controller has room for a packet.
    writer: RefCell<Option<Waker>>,
    /// The host waits until the driver takes a packet. Until then, it reads nothing new, because it could have to
    /// answer that too, and its queue is short.
    is_sending: Cell<bool>,
    /// The queue of the host was empty when the turn of the program began.
    takes_more: Cell<bool>,
    /// Something in the program waits until a phone has room.
    sender: RefCell<Option<Waker>>,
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
            is_device: false,
            pairing: Pairing::new(),
            reader: RefCell::new(None),
            writer: RefCell::new(None),
            is_sending: Cell::new(false),
            takes_more: Cell::new(true),
            sender: RefCell::new(None),
        }
    }

    /// For a device that others connect to, and that never asks for their values.
    ///
    /// It drops answers and notifications. The host would keep up to 8 of them for each connection, even
    /// after its end, and nobody would read them. With two connections, no memory for packets would be left.
    ///
    /// It also keeps order when phones pair and encrypt their connections. After each time that the host had its
    /// turn, the program has to call [`Hci::look`], take all of [`Hci::to_end`], and answer [`Hci::claim`] if it
    /// has asked for that. Until then, the host gets nothing more. It also has to tell of each new connection
    /// with [`Hci::served`], and of each that it drops with [`Hci::give_up`].
    ///
    /// No phone can keep the others waiting. There are at most so many `phones` at once, and each has the same
    /// share of the packets. Before each message, the program has to wait for [`Hci::poll_room`]. It also has to
    /// call [`Hci::has_turn`] when its turn begins, [`Hci::is_queued`] when it has sent a message, and
    /// [`Hci::has_read`]. The host can keep `unread` messages about values of one phone for the program. If more
    /// come, those without an answer are lost, and a phone that asks without waiting for its answers has to go.
    pub fn for_device(self, phones: u8, unread: u8) -> Self {
        self.pairing.change_limits(|limits| {
            limits.phones = phones;
            limits.unread = unread;
        });
        Self {
            is_device: true,
            ..self
        }
    }

    /// The program takes this connection from the host.
    pub fn served(&self, connection: ConnHandle) {
        self.pairing.served(connection);
    }

    /// The host had its turn, and now the program has one.
    pub fn has_turn(&self) {
        // While the host waits, its queue does not get shorter. It is there for all phones, and an answer that
        // finds no place in it is lost.
        let takes_more = self.writer.borrow().is_none();
        let took_more = self.takes_more.replace(takes_more);
        if takes_more && (self.pairing.queue_is_empty() || !took_more) {
            wake(&self.sender);
        }
    }

    /// Waits until this phone has room for one more message and the queue of the host is empty, or its connection
    /// ends. There is a little more room for an answer than for anything else, and less while the phone pairs.
    pub fn poll_room(&self, cx: &mut Context, connection: ConnHandle, is_answer: bool) -> Poll<()> {
        let phone = connection.raw().to_le_bytes();
        let takes_more = self.takes_more.get();
        if self.pairing.has_room(phone, is_answer, takes_more) {
            return Poll::Ready(());
        }
        let before = self.sender.replace(Some(cx.waker().clone()));
        // There is one place for all that wait.
        if let Some(before) = before.filter(|before| !before.will_wake(cx.waker())) {
            before.wake();
        }
        Poll::Pending
    }

    /// The program has given the host a message for this phone.
    pub fn is_queued(&self, connection: ConnHandle) {
        self.pairing.is_queued(connection.raw().to_le_bytes());
        // So that there is a next turn, even if the host had nothing to send after all.
        self.wake_reader();
    }

    /// The program has read a message about values from this phone. If it `was_last`, none is left.
    pub fn has_read(&self, connection: ConnHandle, was_last: bool) {
        self.pairing.read(connection.raw().to_le_bytes(), was_last);
    }

    /// Whether this phone has confirmed something that the program has told it with an indication, since the last call.
    pub fn has_confirmed(&self, connection: ConnHandle) -> bool {
        let connection = connection.raw().to_le_bytes();
        self.pairing.take_confirmation(connection)
    }

    /// An answer to this phone is lost. It would wait for that for ever, so its connection ends.
    pub fn has_lost(&self, connection: ConnHandle) {
        self.pairing.end_stuck(connection.raw().to_le_bytes());
        self.wake_reader();
    }

    /// `is_connected` says whether the host still has a connection that the program has taken, and is not ending
    /// it. Also ends a pairing that takes too long, and the connection of a phone that takes no packets.
    pub fn look(&self, is_connected: impl Fn(ConnHandle) -> bool) {
        if self.pairing.look(Instant::now(), is_connected) {
            self.wake_reader();
            wake(&self.sender);
        }
    }

    /// When [`Hci::look`] has to be called again, even if nothing happens.
    pub fn look_at(&self) -> Option<Instant> {
        self.pairing.until()
    }

    /// When this phone last sent data or took a packet, as far as the host has read that. It says nothing about
    /// the empty packets with which both sides keep a connection, because the controller does not tell of them.
    ///
    /// The number of a connection can come again. So ask in each turn of the program, and no more once it is over:
    /// between the end of a connection and the next one, the program always has a turn.
    pub fn heard(&self, connection: ConnHandle) -> Option<Heard> {
        self.pairing.heard(connection.raw().to_le_bytes())
    }

    /// The program is about to drop this connection. If this is true, the host has to keep it until
    /// [`Hci::to_end`] gives it, because it is pairing.
    pub fn give_up(&self, connection: ConnHandle) -> bool {
        self.pairing.give_up(connection)
    }

    /// A connection that has to end now, because the host cannot cope with it.
    pub fn to_end(&self) -> Option<End> {
        let end = self.pairing.take_end();
        if end.is_some() {
            self.wake_reader();
        }
        end
    }

    /// From now on, a phone that pairs does not just get the address that it says is its own. See
    /// [`Hci::claim`].
    pub fn ask_about_claims(&self) {
        self.pairing.ask_about_claims();
    }

    /// What a phone says about itself at the end of its pairing. [`Hci::answer_claim`] has to follow.
    pub fn claim(&self) -> Option<Claim> {
        self.pairing.claim()
    }

    /// If it cannot be true, the pairing fails.
    pub fn answer_claim(&self, is_true: bool) {
        self.pairing.answer_claim(is_true);
        self.wake_reader();
    }

    /// The connection that is pairing now. The host may have a key for it that [`Hci::uses_key`] does not
    /// know yet.
    pub fn pairing(&self) -> Option<ConnHandle> {
        self.pairing.connection()
    }

    /// The key that encrypts this connection, once its pairing is over. The host may have got another one for
    /// the same address since.
    pub fn key_of(&self, connection: ConnHandle) -> Option<[u8; 16]> {
        self.pairing.key_of(connection)
    }

    /// Whether a connection uses this key, or is about to.
    pub fn uses_key(&self, key: &[u8; 16]) -> bool {
        self.pairing.uses(key)
    }

    fn wake_reader(&self) {
        wake(&self.reader);
    }

    /// Phones may have taken packets, or have gone.
    fn places_change(&self) {
        // It stays there until the packet has gone, because `has_turn` looks.
        if let Some(writer) = &*self.writer.borrow() {
            writer.wake_by_ref();
        }
        wake(&self.sender);
    }

    /// Gives a packet to the controller, or drops it if it is for a phone that is about to be disconnected.
    fn poll_write(&self, cx: &mut Context, packet: &[u8]) -> Poll<Result<(), Error>> {
        let to = match *packet {
            [DATA, low, high, ..] if self.is_device => handle(low, high),
            _ => return self.poll_send(cx, packet),
        };
        // Whoever looks there sees that the host waits, for a place or for the driver.
        self.writer.replace(Some(cx.waker().clone()));
        let place = self.pairing.place(to);
        // While the host waits for a place, the reader has to go on: the controller says when there is one.
        let has_waited = self.is_sending.replace(place == Place::Free);
        match place {
            Place::Free => {
                ready!(self.poll_send(cx, packet))?;
                self.is_sending.set(false);
                self.pairing.has_place(to, Instant::now());
            }
            Place::NotNeeded | Place::Later => {}
        }
        if has_waited {
            self.wake_reader();
        }
        if place == Place::Later {
            return Poll::Pending;
        }
        self.writer.take();
        Poll::Ready(Ok(()))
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
            if self.pairing.is_stopped() {
                return Poll::Pending;
            }
            if self.pairing.take_pause() {
                cx.waker().wake_by_ref();
                return Poll::Pending;
            }
            if let Some((packet, length)) = self.pairing.take_later() {
                let to = rx.get_mut(..length).ok_or(Error::Packet)?;
                to.copy_from_slice(&packet[..length]);
                self.places_change();
                return Poll::Ready(Ok(length));
            }
            if self.pairing.is_stopped() {
                return Poll::Pending;
            }
            if self.is_sending.get() {
                return Poll::Pending;
            }
            let packet = self.link.poll_receive(cx);
            self.pairing.has_read(packet.is_pending());
            let packet = ready!(packet);
            let to = rx.get_mut(..packet.len()).ok_or(Error::Packet)?;
            to.copy_from_slice(&packet);
            if packet[0] == EVENT {
                self.places_change();
            }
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
                // A controller that cannot do this is fine, because the host does it too. But the host would end.
                (Some((command @ (CLEAR_RESOLVING | RESOLVE), 1..)), _) if packet.len() == 7 => {
                    let done = [EVENT, COMMAND_COMPLETE, 4, 1, command[0], command[1], 0];
                    to.copy_from_slice(&done);
                    return Poll::Ready(Ok(done.len()));
                }
                // The phone has just gone, and its event comes next. The host would end for this too. It expects
                // the number of the connection, but does not look at it.
                (Some((USE_KEY, 1..)), _) => {
                    let done = [
                        EVENT,
                        COMMAND_COMPLETE,
                        6,
                        1,
                        USE_KEY[0],
                        USE_KEY[1],
                        0,
                        0,
                        0,
                    ];
                    let to = rx.get_mut(..done.len()).ok_or(Error::Packet)?;
                    to.copy_from_slice(&done);
                    return Poll::Ready(Ok(done.len()));
                }
                (_, &[DATA, low, high, ..]) => {
                    self.owed.set(Some([low, high & 0x0F]));
                    self.gave_way.set(false);
                    let now = Instant::now();
                    let is_open = now < self.pairing_until.get();
                    if self.is_device {
                        if self.pairing.data(to, now, is_open) == Go::Not {
                            continue;
                        }
                    } else if starts_pairing(to) && !is_open {
                        refuse_pairing(to);
                    }
                    check_values(to, !self.is_device);
                    if self.is_device {
                        if self.pairing.arrives(to) == Go::Not {
                            continue;
                        }
                        self.pairing.passes(to);
                    }
                    return Poll::Ready(Ok(packet.len()));
                }
                // The host would give all of them to each phone, and stop its queue for a phone that has used
                // them up. Now it never waits for that, and `poll_write` counts instead.
                (Some((READ_BUFFER_SIZE, 0)), &[_, _, _, _, _, _, _, _, _, places])
                    if self.is_device && places > 0 =>
                {
                    self.pairing.change_limits(|limits| limits.places = places);
                    to[9] = u8::MAX;
                    return Poll::Ready(Ok(packet.len()));
                }
                (_, &[EVENT, COMPLETED_PACKETS, ..]) if self.is_device => {
                    self.pairing.taken(to, Instant::now());
                    return Poll::Ready(Ok(packet.len()));
                }
                (_, &[EVENT, pairing::LE, 19, pairing::CONNECTED, ..]) if self.is_device => {
                    self.pairing.event(to);
                    return Poll::Ready(pairing::with_shown_address(&packet, rx));
                }
                (_, &[EVENT, pairing::LE, 31, pairing::CONNECTED_LONGER, ..])
                    if self.is_device && packet.len() == 34 =>
                {
                    self.pairing.event(to);
                    pairing::add_shown_address(to);
                    return Poll::Ready(Ok(packet.len()));
                }
                _ if self.is_device && self.pairing.event(to) == Go::Not => {}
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

fn wake(place: &RefCell<Option<Waker>>) {
    if let Some(waker) = place.take() {
        waker.wake();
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
/// The most that a device agrees to. A longer message would need two packets, with the 4 bytes in front of it.
const MOST_LIMIT: u16 = BUFFER_SIZE as u16 - 4;

/// Drops a message about values that the host cannot read without a panic, and raises a limit that is too low.
/// If this side is a device, nobody `takes_answers`. Then it drops them too, and lowers a limit that is too high.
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
                let most = if takes_answers { u16::MAX } else { MOST_LIMIT };
                let limit = u16::from_le_bytes([*low, *high]).clamp(LEAST_LIMIT, most);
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
        if self.is_device {
            self.pairing.sent(bytes);
        }
        if let [COMMAND, low, high, _, settings @ ..] = bytes {
            match [*low, *high] {
                RANDOM => {
                    self.random_asked.update(|asked| asked + 1);
                    self.wake_reader();
                    return Ok(());
                }
                // The host asks for one packet at a time, and then does not use it. No sound.
                HOST_BUFFER_SIZE => {
                    settings.copy_from_slice(&[BUFFER_SIZE, 0, 0, BUFFERS, 0, 0, 0]);
                }
                RESET => {
                    // The host before this one may have been dropped while it waited.
                    self.is_sending.set(false);
                    self.takes_more.set(true);
                    self.writer.take();
                    self.wake_reader();
                    self.owed.set(None);
                    self.must_limit.set(false);
                    self.random_asked.set(0);
                    self.pairing.reset();
                }
                _ => {}
            }
        }
        poll_fn(|cx| self.poll_write(cx, bytes)).await
    }
}

#[cfg(test)]
mod tests;
