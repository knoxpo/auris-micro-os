//! A Bluetooth LE device that offers values to phones, on any [`Link`]. Programs use it as
//! `auris::bluetooth`, with the decorators for a [device](Services) and a [service](Service).
//!
//! The Bluetooth host is TrouBLE. Only this package names it.
#![no_std]

mod key;
#[cfg(feature = "signal")]
mod signal;

use core::{
    cell::{Cell, RefCell},
    fmt,
    future::{Future, poll_fn},
    marker::PhantomData,
    ops::Deref,
    pin::pin,
    task::{Context, Poll, ready},
};

use auris_bluetooth::Hci;
pub use auris_bluetooth::Link;
use auris_bluetooth::{Claim, ConnHandle, Heard, MOST_CONNECTIONS};
use embassy_futures::select::{Either3, select3};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex};
use embassy_time::{Duration, Instant, Timer};
use key::Layout;
pub use key::{Key, NoKey};
#[cfg(feature = "signal")]
use signal::Signals;
use trouble_host::{
    Error as HostError,
    att::{AttClient, AttReq, AttUns},
    attribute::Service as NewService,
    config::CLIENT_ATT_TABLE_SIZE,
    gatt::GattData,
    prelude::*,
};
/// What the type of a value needs: how it becomes bytes, and how it is read from them. Numbers, `bool`,
/// arrays of bytes, and the `Vec` and `String` of the package `heapless` have both.
pub use trouble_host::{
    attribute::Uuid,
    types::gatt_traits::{AsGatt, FromGatt, FromGattError},
};

type Pool = DefaultPacketPool;
#[doc(hidden)]
pub type Table<'d, const N: usize> = AttributeTable<'d, NoopRawMutex, N>;
type Server<'d, const N: usize, const C: usize> = AttributeServer<'d, NoopRawMutex, Pool, N, C>;

/// The radio, ready for a device. `run`, which the decorator adds to the device, takes it.
// Only the driver, so that it is nothing to copy on the ESP32. A program holds it in its future, and the compiler
// can only leave out copies of the whole future on the stack if there is little in it before it starts.
pub struct Bluetooth<L>(L);

impl<L: Link> Bluetooth<L> {
    pub fn new(link: L) -> Self {
        Self(link)
    }
}

/// Why something did not work.
#[derive(Debug)]
pub enum Error {
    /// The driver of the radio, or the controller.
    Radio(auris_bluetooth::Error),
    /// The Bluetooth host. If the phone has gone, it says `Disconnected`.
    Host(HostError),
    /// The value has more bytes than one notification to this phone can hold.
    TooLong,
}

impl From<BleHostError<auris_bluetooth::Error>> for Error {
    fn from(error: BleHostError<auris_bluetooth::Error>) -> Self {
        match error {
            BleHostError::Controller(error) => Self::Radio(error),
            BleHostError::BleHost(error) => Self::Host(error),
        }
    }
}
impl From<HostError> for Error {
    fn from(error: HostError) -> Self {
        Self::Host(error)
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
impl core::error::Error for Error {}

/// A value that phones see, in a service. The program changes it with [`Device::set`] and
/// [`Phone::notify`], and finds out about a write with [`Write::get`].
pub struct Value<T> {
    at: Characteristic<[u8]>,
    of: PhantomData<fn() -> T>,
}

impl<T: FromGatt> Value<T> {
    /// If this is the value with that number, whether these bytes make one.
    #[doc(hidden)]
    pub fn check(&self, handle: u16, bytes: &[u8]) -> Option<bool> {
        (handle == self.at.handle).then(|| T::from_gatt(bytes).is_ok())
    }
}

/// What the decorator for a service makes.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` is no Bluetooth service",
    label = "a service is a struct with `#[bluetooth::service(uuid = \"...\")]`"
)]
pub trait Service: Sized {
    const UUID: Uuid;
    /// How many entries it needs in the table of the device.
    const ENTRIES: usize;
    /// How many bytes its values need at most.
    const BYTES: usize;
    /// How many of its values have `notify`.
    const NOTIFY: usize;
    fn build<const N: usize>(to: Builder<'_, '_, N>) -> Self;
    fn check(&self, handle: u16, bytes: &[u8]) -> Option<bool>;
}

/// What the decorator for a device makes.
#[doc(hidden)]
pub trait Services: Sized {
    const NAME: &'static str;
    /// Of the first service, which the device advertises.
    const UUID: Uuid;
    const ENTRIES: usize;
    const BYTES: usize;
    const NOTIFY: usize;
    /// How many phones it can remember.
    const REMEMBER: usize;
    fn build<'d, const N: usize>(table: &mut Table<'d, N>, store: &mut &'d mut [u8]) -> Self;
    fn check(&self, handle: u16, bytes: &[u8]) -> Option<bool>;
}

/// How many values with `notify` a device can have. The host writes down in 64 bytes what a phone has
/// subscribed to, and panics if that is too little. Service Changed takes one place.
#[doc(hidden)]
pub const MOST_NOTIFY: usize = 9;
const _: () = assert!(4 + 6 * (1 + MOST_NOTIFY) <= CLIENT_ATT_TABLE_SIZE);

/// Adds one service.
#[doc(hidden)]
pub fn build<'d, S: Service, const N: usize>(
    table: &mut Table<'d, N>,
    store: &mut &'d mut [u8],
) -> S {
    let service = table.add_service(NewService::new(S::UUID));
    S::build(Builder { service, store })
}

/// Adds the values of one service.
#[doc(hidden)]
pub struct Builder<'r, 'd, const N: usize> {
    service: ServiceBuilder<'r, 'd, NoopRawMutex, N>,
    store: &'r mut &'d mut [u8],
}

impl<const N: usize> Builder<'_, '_, N> {
    /// `uses` are the bits that Bluetooth has for them.
    pub fn value<T: AsGatt>(&mut self, uuid: Uuid, uses: u8, paired: bool, initial: T) -> Value<T> {
        let store = core::mem::take(self.store);
        let (own, rest) = store.split_at_mut(T::MAX_SIZE);
        *self.store = rest;
        let uses = CharacteristicProps::from(uses);
        let mut value = self.service.add_characteristic(uuid, uses, initial, own);
        if paired {
            use CharacteristicProp::{Notify, Read, Write, WriteWithoutResponse};
            let encrypted = PermissionLevel::EncryptionRequired;
            // Anything else stays forbidden.
            if uses.any(&[Read]) {
                value = value.read_permission(encrypted);
            }
            if uses.any(&[Write, WriteWithoutResponse]) {
                value = value.write_permission(encrypted);
            }
            if uses.any(&[Notify]) {
                value = value.cccd_permission(encrypted);
            }
        }
        Value {
            at: value.build().to_raw(),
            of: PhantomData,
        }
    }
}

/// The entries of the two services that every device has.
const OWN_ENTRIES: usize = 7 + 6;

/// Adds the two services that every device has. They come first and always have the same size, because
/// Bluetooth does not let the handle of Service Changed move. Returns the places of Service Changed and of the hash.
fn add_own<'d, const N: usize>(
    table: &mut Table<'d, N>,
    name: &'d str,
) -> (Characteristic<[u8; 4]>, Characteristic<[u8; 16]>) {
    // The same as TrouBLE makes.
    let mut access = table.add_service(NewService::new(service::GAP));
    access.add_characteristic_ro(characteristic::DEVICE_NAME, name);
    access.add_characteristic_ro(characteristic::APPEARANCE, &appearance::UNKNOWN);
    access.add_characteristic_ro(characteristic::CENTRAL_ADDRESS_RESOLUTION, &1u8);

    // With this service empty, a phone may believe that the layout never changes, and keep it for ever.
    // Service Changed says that it can change. The layout stays the same while the program runs. So only a phone with a
    // stored key can have an old one, after an update of the program. See `Told`.
    let mut attributes = table.add_service(NewService::new(service::GATT));
    let changed = characteristic::SERVICE_CHANGED;
    let changed =
        attributes.add_characteristic_small(changed, [CharacteristicProp::Indicate], EVERY_HANDLE);
    let changed = changed.build();
    // A phone that remembers the hash of a layout can see whether this is still the same one.
    let hash = characteristic::DATABASE_HASH;
    let hash = attributes.add_characteristic_small(hash, [CharacteristicProp::Read], [0; 16]);
    let hash = hash.build();
    debug_assert_eq!(table.len(), OWN_ENTRIES);
    (changed, hash)
}

/// What Service Changed says: from the first handle to the last one, anything can be different.
const EVERY_HANDLE: [u8; 4] = [1, 0, 0xFF, 0xFF];

/// How many entries the table of a device needs.
#[doc(hidden)]
pub const fn entries<S: Services>() -> usize {
    OWN_ENTRIES + S::ENTRIES
}

/// How many phones a device can remember.
pub const PHONES: usize = 4;

/// The services, the table and the keys, whose sizes are no part of the type of a [`Device`].
trait Offer {
    fn set(&self, at: &Characteristic<[u8]>, bytes: &[u8]) -> Result<(), HostError>;
    fn check(&self, handle: u16, bytes: &[u8]) -> Option<bool>;
    /// Also gives the number of the seat that the phone has until [`Offer::leave`].
    fn serve<'a>(&'a self, to: Connection<'a, Pool>) -> Result<(Gatt<'a>, usize), HostError>;
    fn leave(&self, seat: usize, phone: &Connection<'_, Pool>);
    fn know(&self, keys: [Option<Key>; PHONES]);
    fn take_new_keys(&self);
    fn known(&self, phone: &Connection<'_, Pool>) -> Option<usize>;
    fn key(&self, seat: usize, phone: &Connection<'_, Pool>) -> Result<Key, NoKey>;
    /// Waits until one more message can be made and sent to this phone. Also ready if the phone has gone.
    fn poll_room(&self, phone: &Connection<'_, Pool>, kind: Kind, cx: &mut Context) -> Poll<()>;
    fn note(&self, phone: &Connection<'_, Pool>, note: Note);
    /// Whether the device has ended this connection because the phone kept others waiting.
    fn is_stuck(&self, seat: usize) -> bool;
    fn heard(&self, seat: usize) -> Option<Instant>;
    /// Tells a known phone that the layout has changed, if it does not know that yet and there is room.
    fn tell(&self, seat: usize, phone: &Connection<'_, Pool>, cx: &mut Context);
    /// This phone has just paired, so it has looked at the layout in this connection.
    fn has_paired(&self, seat: usize);
    #[cfg(feature = "signal")]
    fn signals(&self) -> &Signals;
}

/// What the program sends.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Answer,
    News,
}

/// What the flow of messages has to know.
enum Note {
    /// The host has got a message for the phone.
    Sent,
    /// The host had no room for an answer.
    Lost,
    Read,
    NothingToRead,
}
type Gatt<'a> = GattConnection<'a, 'a, Pool>;

/// A phone that has a [`Phone`] now.
#[derive(Clone, Copy)]
struct Seat {
    /// As it was when it connected.
    who: Identity,
    connection: ConnHandle,
    is_stuck: bool,
    heard: Heard,
    told: Told,
}

/// Whether a phone knows the layout that the values have now.
///
/// A phone with a stored key may keep the layout for ever, until Service Changed tells it that there is another one. Its
/// subscription to that stays too. So the stored key has the layout that the phone last knew, and says with zeros that it
/// has not subscribed. A phone without a stored key has to look by itself in each connection.
#[derive(Clone, Copy, PartialEq)]
enum Told {
    /// Nobody has looked yet what is in the stored key.
    New,
    /// It may have this older layout.
    Not(Layout),
    /// It was told, and has not confirmed it yet. Bluetooth allows no second message until then.
    Waits(Layout),
    Yes,
}

/// How many messages of one phone wait for the program at most. All wait in the same memory. So there have to be
/// some places left for other phones, and for the message that the program has and its answer.
const fn unread(phones: usize) -> u8 {
    /// What the host has room for.
    const MOST: usize = 8;
    let share = DEFAULT_PACKETS / phones - 1;
    if share < MOST {
        share as u8
    } else {
        MOST as u8
    }
}
/// How many places the memory for packets has. The host has a setting for it, and `run` checks that this is it.
const DEFAULT_PACKETS: usize = 16;

/// Until the next look, if there is no memory for a packet. Nobody says when there is.
const AGAIN: Duration = Duration::from_millis(10);

struct Offered<'h, 's, 'r, 'd, S, L: Link, const N: usize, const C: usize, const K: usize> {
    services: S,
    server: Server<'d, N, C>,
    hci: &'h Hci<L>,
    stack: &'s Stack<'r, Controller<'h, L>, Pool>,
    seats: [Cell<Option<Seat>>; C],
    /// The program has dropped this phone in the middle of its pairing. The host has to forget that first.
    dropped: RefCell<Option<Connection<'s, Pool>>>,
    /// What the program has said that it knows. The keys in the host follow this.
    known: RefCell<[Option<Key>; K]>,
    layout: Layout,
    /// Service Changed.
    changed: Characteristic<[u8; 4]>,
    /// The program can store a new key for a phone that it knows.
    takes_new_keys: Cell<bool>,
    /// How many phones that are here have paired, and could be stored but are not.
    waiting: Cell<usize>,
    #[cfg(feature = "signal")]
    signals: Signals,
}

impl<S: Services, L: Link, const N: usize, const C: usize, const K: usize> Offer
    for Offered<'_, '_, '_, '_, S, L, N, C, K>
{
    fn set(&self, at: &Characteristic<[u8]>, bytes: &[u8]) -> Result<(), HostError> {
        self.server.table().set(at, bytes)
    }
    fn check(&self, handle: u16, bytes: &[u8]) -> Option<bool> {
        self.services.check(handle, bytes)
    }
    fn serve<'a>(&'a self, to: Connection<'a, Pool>) -> Result<(Gatt<'a>, usize), HostError> {
        self.hci.served(to.handle());
        // The host knows phones by their address only. If this one was here before, and the program still has
        // that `Phone`, both would share one list of subscriptions, and lose it with the older one.
        let who = to.peer_identity();
        let mut seats = self.seats.iter().map(Cell::get);
        if seats.any(|other| other.is_some_and(|other| other.who.match_identity(&who))) {
            return Err(HostError::Busy);
        }
        let free = self.seats.iter().position(|seat| seat.get().is_none());
        let seat = free.ok_or(HostError::Busy)?;
        if K > 0 {
            self.offer_place(&to);
        }
        let gatt = to.with_attribute_server(&self.server)?;
        // The host remembers the subscriptions of a phone with a stored key, but gives them to everyone who
        // uses its address.
        if K > 0
            && let Some(mut table) = self.server.get_client_att_table(gatt.raw())
        {
            table.clear();
            self.server.set_client_att_table(gatt.raw(), &table.view());
        }
        self.seats[seat].set(Some(Seat {
            who,
            connection: gatt.raw().handle(),
            is_stuck: false,
            heard: self.hci.heard(gatt.raw().handle()).unwrap_or(Heard {
                at: Instant::now(),
                is_over: true,
            }),
            told: Told::New,
        }));
        Ok((gatt, seat))
    }
    fn leave(&self, seat: usize, phone: &Connection<'_, Pool>) {
        self.seats[seat].set(None);
        let phone = phone.handle();
        if self.hci.give_up(phone) {
            self.dropped.replace(self.stack.get_connected_handle(phone));
        }
    }

    fn know(&self, keys: [Option<Key>; PHONES]) {
        for (to, key) in self.known.borrow_mut().iter_mut().zip(keys) {
            *to = key;
        }
        self.tidy();
        self.offer_places();
    }
    fn take_new_keys(&self) {
        self.takes_new_keys.set(true);
        self.offer_places();
    }
    fn known(&self, phone: &Connection<'_, Pool>) -> Option<usize> {
        if K == 0 {
            return None;
        }
        let used = self.used(phone)?;
        let known = self.known.borrow();
        let is_it = |key: &Option<Key>| key.as_ref().is_some_and(|key| key.secret() == used);
        known.iter().position(is_it)
    }
    fn key(&self, seat: usize, phone: &Connection<'_, Pool>) -> Result<Key, NoKey> {
        if K == 0 {
            return Err(NoKey::NotKept);
        }
        let used = self.used(phone).ok_or(NoKey::NotPaired)?;
        if let Some(place) = self.known(phone) {
            let layout = self.layout_of(seat, phone);
            let known = self.known.borrow();
            let key = known[place].clone().ok_or(NoKey::NotKept);
            return key.map(|key| key.with_layout(layout));
        }
        let bond = self.stack.with_bond_information(|bonds| {
            let mut mine = bonds.iter().filter(|b| b.ltk.to_le_bytes() == used);
            mine.next().map(|bond| (bond.identity, bond.is_bonded))
        });
        let (identity, is_kept) = bond.ok_or(NoKey::NotKept)?;
        let key = Key::new(&identity, used).filter(|_| is_kept);
        let key = key.map(|key| key.with_layout(self.layout_of(seat, phone)));
        if let Some(place) = place_of(&self.known.borrow()[..], &identity) {
            return Err(NoKey::Taken { place, key });
        }
        key.ok_or(NoKey::NotKept)
    }

    fn poll_room(&self, phone: &Connection<'_, Pool>, kind: Kind, cx: &mut Context) -> Poll<()> {
        if !phone.is_connected() {
            return Poll::Ready(());
        }
        ready!(self.hci.poll_room(cx, phone.handle(), kind == Kind::Answer));
        // Nothing else runs until it is used.
        if Pool::allocate().is_none() {
            let _ = pin!(Timer::after(AGAIN)).poll(cx);
            return Poll::Pending;
        }
        Poll::Ready(())
    }
    fn note(&self, phone: &Connection<'_, Pool>, note: Note) {
        // The number of the connection may already belong to another phone.
        if !phone.is_connected() {
            return;
        }
        let phone = phone.handle();
        match note {
            Note::Sent => self.hci.is_queued(phone),
            Note::Lost => self.hci.has_lost(phone),
            Note::Read => self.hci.has_read(phone, false),
            Note::NothingToRead => self.hci.has_read(phone, true),
        }
    }
    fn is_stuck(&self, seat: usize) -> bool {
        self.seats[seat].get().is_some_and(|seat| seat.is_stuck)
    }
    fn heard(&self, seat: usize) -> Option<Instant> {
        self.seats[seat].get().map(|seat| seat.heard.at)
    }
    fn tell(&self, seat: usize, phone: &Connection<'_, Pool>, cx: &mut Context) {
        if K == 0 {
            return;
        }
        match self.told(seat, phone) {
            Told::Not(before) if self.wants_changes(phone) => {
                if self.poll_room(phone, Kind::News, cx).is_pending() || !phone.is_connected() {
                    return;
                }
                let news = AttUns::Indicate {
                    handle: self.changed.handle,
                    data: &EVERY_HANDLE,
                };
                // What came before that confirms something else.
                let _ = self.hci.has_confirmed(phone.handle());
                // There is room, so this waits for nothing.
                let sent = pin!(GattData::send_unsolicited(phone, news)).poll(cx);
                if matches!(sent, Poll::Ready(Ok(()))) {
                    self.note(phone, Note::Sent);
                    self.set_told(seat, Told::Waits(before));
                }
            }
            Told::Waits(_) if self.hci.has_confirmed(phone.handle()) => {
                self.set_told(seat, Told::Yes);
            }
            _ => {}
        }
    }
    fn has_paired(&self, seat: usize) {
        self.set_told(seat, Told::Yes);
    }
    #[cfg(feature = "signal")]
    fn signals(&self) -> &Signals {
        &self.signals
    }
}

/// How a phone subscribes to something that it has to confirm.
const INDICATE: [u8; 2] = [2, 0];

/// The place of the phone that has the same address or could have it.
fn place_of(known: &[Option<Key>], who: &Identity) -> Option<usize> {
    let is_it = |key: &Option<Key>| {
        key.as_ref()
            .is_some_and(|key| key.identity().match_identity(who))
    };
    known.iter().position(is_it)
}

impl<S: Services, L: Link, const N: usize, const C: usize, const K: usize>
    Offered<'_, '_, '_, '_, S, L, N, C, K>
{
    /// Writes down when each phone was last heard. At the beginning of each turn, because another connection can have
    /// the same number later.
    fn listen(&self) {
        for place in &self.seats {
            let Some(seat) = place.get().filter(|seat| !seat.heard.is_over) else {
                continue;
            };
            if let Some(heard) = self.hci.heard(seat.connection) {
                place.set(Some(Seat { heard, ..seat }));
            }
        }
    }

    fn set_told(&self, seat: usize, told: Told) {
        if let Some(before) = self.seats[seat].get() {
            self.seats[seat].set(Some(Seat { told, ..before }));
        }
    }

    /// Whether this phone has subscribed to Service Changed.
    fn wants_changes(&self, phone: &Connection<'_, Pool>) -> bool {
        let table = self.server.get_client_att_table(phone);
        let place = self.changed.cccd_handle.unwrap_or_default();
        table.is_some_and(|table| {
            table
                .get(place)
                .is_some_and(|how| how[0] & INDICATE[0] != 0)
        })
    }

    /// Looks into the stored key, once the connection is encrypted with it. Only then it is surely this phone, and gets back
    /// its subscription to Service Changed.
    fn told(&self, seat: usize, phone: &Connection<'_, Pool>) -> Told {
        let told = self.seats[seat].get().map_or(Told::Yes, |seat| seat.told);
        let (Told::New, Some(place)) = (told, self.known(phone)) else {
            return told;
        };
        let known = self.known.borrow();
        let layout = known[place].as_ref().map_or(self.layout, Key::layout);
        if layout != Layout::default()
            && let Some(mut table) = self.server.get_client_att_table(phone)
        {
            let place = self.changed.cccd_handle.unwrap_or_default();
            // Every phone has a place for this.
            let _ = table.write(place, 0, &INDICATE);
            self.server.set_client_att_table(phone, &table.view());
        }
        let told = match layout == self.layout {
            true => Told::Yes,
            false => Told::Not(layout),
        };
        self.set_told(seat, told);
        told
    }

    /// What to store with the key of this phone.
    fn layout_of(&self, seat: usize, phone: &Connection<'_, Pool>) -> Layout {
        let told = self.told(seat, phone);
        match (self.wants_changes(phone), told) {
            (false, _) => Layout::default(),
            (true, Told::Not(before) | Told::Waits(before)) => before,
            (true, Told::New | Told::Yes) => self.layout,
        }
    }

    /// The key that this connection really uses.
    fn used(&self, phone: &Connection<'_, Pool>) -> Option<[u8; 16]> {
        let is_encrypted = phone.security_level().is_ok_and(|level| level.encrypted());
        let used = || self.hci.key_of(phone.handle());
        is_encrypted.then(used).flatten()
    }

    /// Sets what the phone hears when it pairs: whether the device is going to keep its key.
    fn offer_place(&self, phone: &Connection<'_, Pool>) {
        let who = phone.peer_identity();
        let known = self.known.borrow();
        let free = known.iter().filter(|key| key.is_none()).count();
        let has_place = match place_of(&known[..], &who) {
            Some(_) => self.takes_new_keys.get(),
            None => self.waiting.get() < free,
        };
        // It fails if the phone has gone.
        let _ = phone.set_bondable(has_place);
    }

    fn offer_places(&self) {
        self.stack
            .connections()
            .for_each(|phone| self.offer_place(&phone));
    }

    /// Does what has to happen after each turn of the host.
    fn tidy(&self) {
        let connected = |handle| self.stack.get_connected_handle(handle);
        self.hci.look(|handle| connected(handle).is_some());
        while let Some(end) = self.hci.to_end() {
            let Some(connection) = connected(end.connection) else {
                continue;
            };
            for place in &self.seats {
                if let Some(seat) = place.get().filter(|s| s.connection == end.connection) {
                    let is_stuck = end.is_stuck;
                    place.set(Some(Seat { is_stuck, ..seat }));
                }
            }
            connection.disconnect();
        }
        let has_ended = |phone: &mut Connection<'_, Pool>| !phone.is_connected();
        drop(self.dropped.borrow_mut().take_if(has_ended));
        if K == 0 {
            return;
        }
        if let Some(claim) = self.hci.claim() {
            self.hci.answer_claim(self.believes(&claim));
        }
        // While a phone pairs, and as long as it is connected, the host needs its new key, and may have thrown
        // away a stored one with the same address for it. Afterwards, the stored one comes back.
        let pairing = self
            .hci
            .pairing()
            .and_then(|handle| self.stack.get_connected_handle(handle));
        let pairing = pairing.map(|connection| connection.peer_identity());
        let known = self.known.borrow();
        let is_known = |secret: &[u8; 16]| known.iter().flatten().any(|k| k.secret() == *secret);
        let surplus = |bond: &&BondInformation| {
            let secret = bond.ltk.to_le_bytes();
            let is_new = pairing.is_some_and(|who| who.match_identity(&bond.identity));
            !is_known(&secret) && !self.hci.uses_key(&secret) && !is_new
        };
        let next = || {
            let find = |bonds: &[BondInformation]| bonds.iter().find(surplus).map(|b| b.identity);
            self.stack.with_bond_information(find)
        };
        while let Some(who) = next() {
            if self.stack.remove_bond_information(who).is_err() {
                break;
            }
        }
        for key in known.iter().flatten() {
            let (who, secret) = (key.identity(), key.secret());
            let is_there = |bonds: &[BondInformation]| {
                // Almost always the first one is true, and it is much faster.
                bonds.iter().any(|bond| bond.ltk.to_le_bytes() == secret)
                    || bonds.iter().any(|bond| bond.identity.match_identity(&who))
            };
            if !self.stack.with_bond_information(is_there) {
                // There is room for all of them.
                let _ = self.stack.add_bond_information(key.bond());
            }
        }
        // A new key for a known phone takes no free place.
        let is_waiting = |b: &&BondInformation| {
            let is_new = !is_known(&b.ltk.to_le_bytes());
            b.is_bonded && is_new && place_of(&known[..], &b.identity).is_none()
        };
        let count = |bonds: &[BondInformation]| bonds.iter().filter(is_waiting).count();
        let waiting = self.stack.with_bond_information(count);
        if self.waiting.replace(waiting) != waiting {
            self.offer_places();
        }
    }

    /// Whether the address that a phone gives itself can be its own. It must fit to the one that it uses, and
    /// must not be that of another phone. The host would mix up the two.
    fn believes(&self, claim: &Claim) -> bool {
        let Some(connection) = self.stack.get_connected_handle(claim.connection) else {
            return false;
        };
        let own = connection.peer_identity();
        let claimed = key::identity(claim.is_random, claim.address, claim.resolving_key);
        let known = self.known.borrow();
        let known = known.iter().flatten().map(Key::identity);
        let here = self.seats.iter().filter_map(Cell::get).map(|seat| seat.who);
        let mut others = known.chain(here).filter(|who| !who.match_identity(&own));
        claimed.match_identity(&own) && !others.any(|who| who.match_identity(&claimed))
    }
}

/// The running device. It also has the services, by the names of their fields.
pub struct Device<'a, S, L: Link> {
    services: &'a S,
    offer: &'a dyn Offer,
    hci: &'a Hci<L>,
    advertise: Mutex<NoopRawMutex, Peripheral<'a, Controller<'a, L>, Pool>>,
}
type Controller<'a, L> = ExternalController<&'a Hci<L>, 1>;

impl<S, L: Link> Deref for Device<'_, S, L> {
    type Target = S;
    fn deref(&self) -> &S {
        self.services
    }
}

impl<'a, S: Services, L: Link> Device<'a, S, L> {
    /// Shows the device to everyone near, until a phone connects. Then nobody sees it any more, unless
    /// this is called again. Giving it up, for example with `select`, ends it too, and a phone that connects
    /// at that moment is disconnected.
    ///
    /// If several tasks call it at once, they get a phone one after the other. Each needs a connection of
    /// its own, see `connections` at the decorator of the device.
    pub async fn advertise(&self) -> Result<Phone<'a>, Error> {
        let mut data = [0; 31];
        let mut answer = [0; 31];
        let flags = AdStructure::Flags(LE_GENERAL_DISCOVERABLE | BR_EDR_NOT_SUPPORTED);
        let (short, long);
        let service = match S::UUID {
            Uuid::Uuid16(uuid) => {
                short = [uuid];
                AdStructure::IncompleteServiceUuids16(&short)
            }
            Uuid::Uuid128(uuid) => {
                long = [uuid];
                AdStructure::IncompleteServiceUuids128(&long)
            }
            Uuid::Uuid32(_) => unreachable!("the decorator makes none"),
        };
        let encode = |parts: &[_], to: &mut [u8]| {
            AdStructure::encode_slice(parts, to).expect("the decorator checks the name")
        };
        let used = encode(&[flags, service], &mut data);
        let name = AdStructure::CompleteLocalName(S::NAME.as_bytes());
        let answered = encode(&[name], &mut answer);

        let mut peripheral = self.advertise.lock().await;
        loop {
            let advertisement = Advertisement::ConnectableScannableUndirected {
                adv_data: &data[..used],
                scan_data: &answer[..answered],
            };
            let advertiser = peripheral
                .advertise(&Default::default(), advertisement)
                .await?;
            // A phone can be gone before it is served, or its older `Phone` is still there. Then the next one
            // gets its turn.
            if let Ok(connection) = advertiser.accept().await
                && let Ok((gatt, seat)) = self.offer.serve(connection)
            {
                let offer = self.offer;
                return Ok(Phone { gatt, offer, seat });
            }
        }
    }

    /// Ends connections that nobody asked for: the phone came while `advertise` was given up.
    fn turn_away(&self) {
        if let Ok(mut peripheral) = self.advertise.try_lock()
            && let Some(phone) = peripheral.try_accept()
        {
            self.hci.served(phone.handle());
        }
    }

    /// Changes what phones read. It tells nobody, unlike [`Phone::notify`].
    pub fn set<T: AsGatt>(&self, value: &Value<T>, new: &T) {
        self.offer
            .set(&value.at, new.as_gatt())
            .expect("a value has room for its type");
    }

    /// Phones can start to pair until then. Before the first call, none can. A time in the past ends it,
    /// and [`Instant::MAX`] never does.
    ///
    /// Pairing encrypts the connection. It does not say who the phone is: during that time, any phone
    /// near can pair. One phone pairs at a time, for at most 31 seconds, and others are refused meanwhile.
    ///
    /// Without [`Device::know`], a phone has to pair again on each connection. A phone that the device knows
    /// comes back without it. Only while another one pairs, it is disconnected and has to try again.
    pub fn allow_pairing_until(&self, end: Instant) {
        self.hci.allow_pairing_until(end);
    }

    /// From now on, the device knows these phones, and no others. Each has a place. Call it before the first
    /// [`Device::advertise`], and again after each change, always with what is stored now. The device keeps
    /// no list of its own that could say something else.
    ///
    /// A phone whose key is not there any more cannot come back with it. If it is connected, it stays so, but
    /// is not known: drop its [`Phone`].
    ///
    /// The device needs `remember` in its decorator.
    pub fn know(&self, keys: [Option<Key>; PHONES]) {
        const {
            assert!(
                S::REMEMBER > 0,
                "write `remember` into `#[bluetooth::device(...)]` first"
            );
        }
        self.offer.know(keys);
    }

    /// The program can store a new key in place of an old one. Call it only if it can find out that the phone is the same
    /// one, because the address of a phone does not say that. The module `connect` can, and does this by itself.
    ///
    /// From then on, a phone that has forgotten the device, but that the device still knows, hears that its new key is
    /// kept, and [`NoKey::Taken`] has the key. **If the program does not store it after all**, the phone cannot
    /// come back with it, and the person has to remove the device in the Bluetooth settings.
    ///
    /// The device needs `remember` in its decorator.
    pub fn take_new_keys(&self) {
        const {
            assert!(
                S::REMEMBER > 0,
                "write `remember` into `#[bluetooth::device(...)]` first"
            )
        };
        self.offer.take_new_keys();
    }
}

/// A phone, or whatever else has connected. Dropping it ends the connection.
pub struct Phone<'a> {
    gatt: Gatt<'a>,
    offer: &'a dyn Offer,
    seat: usize,
}

impl Drop for Phone<'_> {
    fn drop(&mut self) {
        self.offer.leave(self.seat, self.gatt.raw());
    }
}

/// What a phone does.
#[non_exhaustive]
pub enum Event<'a> {
    /// It writes a value. The device takes it if this is dropped, but see [`Write::accept`].
    Write(Write<'a>),
    /// It has paired, and the connection is encrypted. [`Phone::key`] has its key.
    ///
    /// The encryption begins a little earlier, and from then on the phone can use values with `paired`. If it does
    /// not finish within 31 seconds after it began to pair, [`Event::PairingFailed`] comes instead, and the
    /// connection ends.
    Paired,
    /// The connection is encrypted with the stored key in this place, so it is the same phone as before. That
    /// does not say that it is allowed anything. See [`Device::know`].
    Known(usize),
    /// It tried to pair during the time for it, and that did not work, or it took too long. The connection may go on.
    PairingFailed,
    /// The phone has changed when it meets the device, or has said the same again. After a long pause between two
    /// calls of [`Phone::next`], this can be missing. [`Phone::timing`] is always right.
    Timing(Timing),
    /// The connection has ended. Nothing comes after this. Drop the [`Phone`] now: the same phone cannot
    /// come back before that.
    Disconnected(Reason),
}

/// When a phone and the device meet. The phone decides this, and can change it at any time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    /// From one meeting to the next.
    pub interval: Duration,
    /// How many meetings in a row the device may leave out.
    pub latency: u16,
    /// If one side hears nothing from the other for so long, the connection is lost, with reason 8.
    pub timeout: Duration,
}

impl<'a> Phone<'a> {
    /// Waits for the next event. Reads and subscriptions are answered in here, so a program has to call
    /// this again and again, even if it does not care about events.
    ///
    /// It can be given up while it waits, for example with `select`, and loses nothing. It takes a question of
    /// the phone only when there is room for the answer.
    ///
    /// After a long pause between two calls, all events about pairing and [`Event::Known`] can be missing,
    /// and the end can have the reason [`Reason::UNKNOWN`]. The end itself is never missing.
    pub async fn next(&self) -> Event<'a> {
        poll_fn(|cx| self.poll_next(cx)).await
    }

    /// Nothing can be given up in the middle of this, so there is always somebody who has the message.
    fn poll_next(&self, cx: &mut Context) -> Poll<Event<'a>> {
        let phone = self.gatt.raw();
        loop {
            self.offer.tell(self.seat, phone, cx);
            // The program hears of the end even if there is no room, and of everything about pairing.
            let is_connected = phone.is_connected();
            let has_room = is_connected && self.offer.poll_room(phone, Kind::Answer, cx).is_ready();
            let news = match has_room {
                true => pin!(self.gatt.next()).poll(cx).map(News::from),
                false => pin!(phone.next()).poll(cx).map(News::from),
            };
            let event = match news {
                Poll::Ready(News::Ended(reason)) => return Poll::Ready(self.ended(reason)),
                Poll::Ready(News::Paired) => {
                    if let Some(place) = self.known() {
                        return Poll::Ready(Event::Known(place));
                    }
                    self.offer.has_paired(self.seat);
                    return Poll::Ready(Event::Paired);
                }
                Poll::Ready(News::PairingFailed) => return Poll::Ready(Event::PairingFailed),
                Poll::Ready(News::Timing(timing)) => return Poll::Ready(Event::Timing(timing)),
                Poll::Ready(News::Other) => continue,
                Poll::Ready(News::Question(event)) => event,
                // The host keeps only two events, and forgets the end if there is no room for it. So this looks
                // at the connection too, but only when no event is left. While one can still get lost, there
                // are others, and they wake this task.
                Poll::Pending if !is_connected => {
                    return Poll::Ready(self.ended(Reason::UNKNOWN));
                }
                Poll::Pending => {
                    if has_room {
                        self.offer.note(phone, Note::NothingToRead);
                    }
                    return Poll::Pending;
                }
            };
            self.offer.note(phone, Note::Read);
            let reply = match event {
                GattEvent::Write(write) => {
                    let handle = write.handle();
                    let check = |_, bytes: &[u8]| (self.offer.check(handle, bytes), bytes.len());
                    match write.with_data(check) {
                        (Some(true), _) => {
                            return Poll::Ready(Event::Write(Write {
                                event: Some(write),
                                phone: phone.clone(),
                                offer: self.offer,
                                refusal: None,
                            }));
                        }
                        // A subscription, which always has two bytes. The host would take fewer. They can come
                        // from a phone that remembers a value at this handle.
                        (None, 2) => write.accept(),
                        _ => write.reject(AttErrorCode::INVALID_ATTRIBUTE_VALUE_LENGTH),
                    }
                }
                // The host would compare the value without asking whether the phone may read it, so that the
                // phone could guess it. Phones only need this to find a service.
                event if guesses(event.payload().incoming()) => {
                    event.reject(AttErrorCode::ATTRIBUTE_NOT_FOUND)
                }
                event => event.accept(),
            };
            answer(self.offer, phone, reply);
        }
    }

    fn ended(&self, reason: Reason) -> Event<'a> {
        Event::Disconnected(match self.offer.is_stuck(self.seat) {
            true => Reason::STUCK,
            false => reason,
        })
    }

    /// When the phone and the device meet. After the end of the connection, it is what counted last.
    pub fn timing(&self) -> Timing {
        let now = self.gatt.raw().params();
        Timing {
            interval: now.conn_interval,
            latency: now.peripheral_latency,
            timeout: now.supervision_timeout,
        }
    }

    /// When the phone last sent data or took a packet, or when it connected if that was later. After the end of the
    /// connection, this stays.
    ///
    /// It is the time at which the host has read that, so it can be a little late. A phone that has nothing to say
    /// and gets nothing still meets the device, but nobody hears of that here. So the answer is only as exact as
    /// the device sends often.
    pub fn heard(&self) -> Instant {
        self.offer.heard(self.seat).unwrap_or(Instant::MIN)
    }

    /// How strong the packets of the phone arrive, in dBm: -50 is strong, and below -90 is weak. `None` if the
    /// controller does not know, or if the phone has gone.
    ///
    /// It is probably the value of the last packet that arrived. That was not checked on the ESP32. Then it does not
    /// fall while nothing arrives, so also look at [`Phone::heard`]. Lost packets have no value, so a weak connection
    /// can look better than it is.
    ///
    /// Asks the controller with one short command each time, and never by itself. Once in a second is enough. It can
    /// be given up at any time.
    ///
    /// Only with the feature `bluetooth-signal` of the package `auris`.
    #[cfg(feature = "signal")]
    pub async fn signal(&self) -> Option<i8> {
        let phone = self.gatt.raw();
        if !phone.is_connected() {
            return None;
        }
        let signal = self.offer.signals().ask(phone.handle()).await;
        // Otherwise it can be of another phone that has got the number of this one.
        signal.filter(|_| phone.is_connected())
    }

    /// Waits until the connection has ended, and leaves everything else to [`Phone::next`]. That has to follow
    /// and gives the reason.
    pub async fn has_ended(&self) {
        poll_fn(|_| match self.gatt.raw().is_connected() {
            true => Poll::Pending,
            false => Poll::Ready(()),
        })
        .await;
    }

    /// The place of this phone in what [`Device::know`] was last given, if the connection is encrypted with
    /// that key. It says only that this is the same phone as before. An address alone never counts, because
    /// anyone can claim one.
    pub fn known(&self) -> Option<usize> {
        self.offer.known(self.gatt.raw())
    }

    /// The key of this phone, to be stored. Nothing is remembered until the program has stored it, and has
    /// given it to [`Device::know`]. If the device knows the phone already, it is the stored one, except after an update
    /// that moves values. Then it also says that this phone knows the new layout, as soon as the phone has confirmed that.
    /// So store it again if it is not the same as before. Otherwise the phone is told on each connection.
    ///
    /// Storing takes long. The device goes on with other phones only if that is done in another thread, or
    /// in short steps.
    pub fn key(&self) -> Result<Key, NoKey> {
        self.offer.key(self.seat, self.gatt.raw())
    }

    /// Changes what phones read, and sends it to this one if it has subscribed. Says whether it was sent.
    /// That does not mean that it has arrived.
    ///
    /// It waits while too much for this phone is still on its way, and longer while the phone pairs. If it is
    /// given up meanwhile, nothing is sent, but the value has changed. A phone that takes nothing for 4 seconds is
    /// disconnected.
    pub async fn notify<T: AsGatt>(&self, value: &Value<T>, new: &T) -> Result<bool, Error> {
        let bytes = new.as_gatt();
        if bytes.len() > self.longest() {
            return Err(Error::TooLong);
        }
        self.offer.set(&value.at, bytes)?;
        if !self.has_subscribed(value) {
            return Ok(false);
        }
        let phone = self.gatt.raw();
        poll_fn(|cx| self.offer.poll_room(phone, Kind::News, cx)).await;
        if !phone.is_connected() {
            return Err(Error::Host(HostError::Disconnected));
        }
        value.at.notify_raw(&self.gatt, bytes, false).await?;
        self.offer.note(phone, Note::Sent);
        Ok(self.has_subscribed(value))
    }

    /// Whether [`Phone::notify`] would send this value to the phone.
    pub fn has_subscribed<T>(&self, value: &Value<T>) -> bool {
        value.at.should_notify(&self.gatt)
    }

    /// The most bytes that a notification to this phone can hold. It is 20 until the phone has asked for
    /// more, which most do right after they connect, and 244 at most.
    pub fn longest(&self) -> usize {
        // The host puts a byte for the kind and two for the value in front of it.
        usize::from(self.gatt.raw().att_mtu()) - 3
    }
}

/// Whether a phone asks where a value with these bytes is, and it is not the UUID of a service.
fn guesses(request: AttClient) -> bool {
    const SERVICE: u16 = 0x2800;
    matches!(request, AttClient::Request(AttReq::FindByTypeValue { att_type, .. }) if att_type != SERVICE)
}

/// What comes from the host for one phone.
enum News<'a> {
    Ended(Reason),
    Paired,
    PairingFailed,
    Timing(Timing),
    Other,
    Question(GattEvent<'a, 'a, Pool>),
}

impl<'a> From<GattConnectionEvent<'a, 'a, Pool>> for News<'a> {
    fn from(event: GattConnectionEvent<'a, 'a, Pool>) -> Self {
        match event {
            GattConnectionEvent::Disconnected { reason } => {
                Self::Ended(Reason(reason.into_inner()))
            }
            GattConnectionEvent::PairingComplete { .. } => Self::Paired,
            GattConnectionEvent::PairingFailed(_) => Self::PairingFailed,
            GattConnectionEvent::Gatt { event } => Self::Question(event),
            GattConnectionEvent::ConnectionParamsUpdated {
                conn_interval: interval,
                peripheral_latency: latency,
                supervision_timeout: timeout,
            } => Self::Timing(Timing {
                interval,
                latency,
                timeout,
            }),
            _ => Self::Other,
        }
    }
}

impl From<ConnectionEvent> for News<'_> {
    fn from(event: ConnectionEvent) -> Self {
        match event {
            ConnectionEvent::Disconnected { reason } => Self::Ended(Reason(reason.into_inner())),
            ConnectionEvent::PairingComplete { .. } => Self::Paired,
            ConnectionEvent::PairingFailed(_) => Self::PairingFailed,
            ConnectionEvent::ConnectionParamsUpdated {
                conn_interval: interval,
                peripheral_latency: latency,
                supervision_timeout: timeout,
            } => Self::Timing(Timing {
                interval,
                latency,
                timeout,
            }),
            _ => Self::Other,
        }
    }
}

/// Sends an answer. There is room for it, except perhaps for one that nobody has waited for.
fn answer(offer: &dyn Offer, to: &Connection<'_, Pool>, reply: Result<Reply<'_, Pool>, HostError>) {
    let sent = reply.and_then(Reply::try_send);
    let is_lost = matches!(sent, Err(HostError::OutOfMemory));
    offer.note(to, if is_lost { Note::Lost } else { Note::Sent });
}

/// A phone writes a value.
///
/// The phone hears of it when this is dropped, in whatever way. A phone that misses that could not write
/// anything more, so nothing here can lose it.
pub struct Write<'a> {
    /// `None` only at the very end.
    event: Option<WriteEvent<'a, 'a, Pool>>,
    phone: Connection<'a, Pool>,
    offer: &'a dyn Offer,
    refusal: Option<AttErrorCode>,
}

impl Write<'_> {
    /// What it writes, if it is to this value.
    pub fn get<T: FromGatt>(&self, value: &Value<T>) -> Option<T> {
        let event = self.event.as_ref()?;
        let same = event.handle() == value.at.handle;
        let read = || event.with_data(|_, bytes| T::from_gatt(bytes).ok());
        same.then(read).flatten()
    }

    /// From now on, phones read what this one has written. Tells the phone, if it wants an answer.
    ///
    /// It waits while too much for this phone is still on its way. If it is given up, or if the event is just
    /// dropped, the same happens without waiting.
    pub async fn accept(self) {
        poll_fn(|cx| self.offer.poll_room(&self.phone, Kind::Answer, cx)).await;
    }

    /// The value stays as it was. Tells the phone that it is not allowed, if it wants an answer. Giving this up
    /// changes nothing about that.
    pub fn refuse(self) -> impl Future<Output = ()> {
        self.refuse_with(AttErrorCode::VALUE_NOT_ALLOWED)
    }

    /// The same, but tells the phone that it first has to subscribe to the value with the answers. Bluetooth has
    /// an error for that. See [`Phone::has_subscribed`].
    pub fn refuse_without_subscription(self) -> impl Future<Output = ()> {
        self.refuse_with(AttErrorCode::CCCD_IMPROPERLY_CONFIGURED)
    }

    fn refuse_with(mut self, why: AttErrorCode) -> impl Future<Output = ()> {
        // Now, and not when somebody waits for it.
        self.refusal = Some(why);
        self.accept()
    }
}

impl Drop for Write<'_> {
    fn drop(&mut self) {
        if let Some(event) = self.event.take() {
            let reply = match self.refusal {
                None => event.accept(),
                Some(why) => event.reject(why),
            };
            answer(self.offer, &self.phone, reply);
        }
    }
}

/// Why a connection has ended: a number from the Bluetooth standard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reason(pub u8);

impl Reason {
    /// The program was too slow to find out.
    pub const UNKNOWN: Self = Self(0x1F);
    /// The device has ended it, because the phone took no packets for 4 seconds, or asked more and more
    /// without waiting for the answers. In Bluetooth, this is "no answer in time".
    ///
    /// A phone that meets the device only every 2 seconds has no reserve in these 4 seconds. One packet that is lost
    /// on the air ends its connection too. So does a [`Write`] that the program drops without [`Write::accept`]
    /// or [`Write::refuse`], if there is no memory for the answer at that moment.
    pub const STUCK: Self = Self(0x22);

    /// Neither side wanted it, for example because the phone is too far away. An unknown reason does not
    /// count.
    pub fn is_lost(self) -> bool {
        // Ended by the phone, in three ways, or by us.
        !(0x13..=0x16).contains(&self.0) && self != Self::UNKNOWN
    }
}

/// Runs a device until `work` returns or the radio fails. The decorator gives the right sizes: `N` entries,
/// `B` bytes, `C` connections, `K` phones to remember, and `T`, which is both together.
#[doc(hidden)]
// Not `inline(never)`: then the compiler would build the large future on the stack and copy it to its place.
pub async fn run<
    S,
    L,
    R,
    W,
    const N: usize,
    const B: usize,
    const C: usize,
    const K: usize,
    const T: usize,
>(
    bluetooth: Bluetooth<L>,
    work: W,
) -> Result<R, Error>
where
    S: Services,
    L: Link,
    W: AsyncFnOnce(&Device<'_, S, L>) -> R,
{
    const {
        assert!(
            C <= L::CONNECTIONS,
            "the radio cannot hold so many connections"
        );
        assert!(L::CONNECTIONS <= MOST_CONNECTIONS);
        assert!(K == 0 || K == PHONES);
        assert!(K == S::REMEMBER && T == C + K);
        assert!(trouble_host::config::DEFAULT_PACKET_POOL_SIZE == DEFAULT_PACKETS);
    }
    let hci = &Hci::new(bluetooth.0).for_device(C as u8, unread(C));
    if K > 0 {
        hci.ask_about_claims();
    }
    // No channels beside the one for values. The last number is for keys: those of phones that the device
    // knows, and one for each connection, which is only there for as long as that.
    let mut resources: HostResources<_, Pool, C, 0, 1, T> = HostResources::new();
    let stack = trouble_host::new(Controller::<L>::new(hci), &mut resources).build();

    let mut store = [0; B];
    let mut store = &mut store[..];
    let mut table = Table::<N>::new();
    let (changed, hash) = add_own(&mut table, S::NAME);
    let services = S::build(&mut table, &mut store);
    let bytes = table.hash().to_le_bytes();
    table.set(&hash, &bytes)?;
    let layout: Layout = core::array::from_fn(|n| bytes[n]);
    let offered = Offered::<_, L, N, C, K> {
        services,
        server: Server::new(table),
        hci,
        stack: &stack,
        seats: [const { Cell::new(None) }; C],
        dropped: RefCell::new(None),
        known: RefCell::new([const { None }; K]),
        layout,
        changed,
        takes_new_keys: Cell::new(false),
        waiting: Cell::new(0),
        #[cfg(feature = "signal")]
        signals: Signals::new(),
    };
    let device = Device {
        services: &offered.services,
        offer: &offered,
        hci,
        advertise: Mutex::new(stack.peripheral()),
    };
    let mut runner = stack.runner();
    let host = pin!(runner.run());
    let mut work = pin!(work(&device));
    // The host is polled right before this, so nobody that it lets in stays unserved.
    let work = poll_fn(|cx| {
        hci.has_turn();
        offered.listen();
        let result = work.as_mut().poll(cx);
        device.turn_away();
        offered.tidy();
        // The next turn comes when a pairing has taken too long, or a phone takes nothing.
        if let Some(end) = hci.look_at() {
            let _ = pin!(Timer::at(end)).poll(cx);
        }
        result
    });
    // Here, and not in the future that asks: the program can give that up, and then the host would never get back its
    // right to send a command.
    #[cfg(feature = "signal")]
    let signals = offered.signals.answer(&stack);
    #[cfg(not(feature = "signal"))]
    let signals = core::future::pending::<core::convert::Infallible>();
    match select3(host, work, signals).await {
        Either3::First(ended) => Err(ended
            .err()
            .map_or(Error::Host(HostError::Other), Error::from)),
        Either3::Second(result) => Ok(result),
        Either3::Third(never) => match never {},
    }
}
