//! A Bluetooth LE device that offers values to phones, on any [`Link`]. Programs use it as
//! `auris::bluetooth`, with the decorators for a [device](Services) and a [service](Service).
//!
//! The Bluetooth host is TrouBLE. Only this package names it.
#![no_std]

use core::{fmt, future::poll_fn, marker::PhantomData, ops::Deref, pin::pin, task::Poll};

use auris_bluetooth::Hci;
pub use auris_bluetooth::Link;
use embassy_futures::select::{Either, select};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex};
use embassy_time::Instant;
use trouble_host::{
    Error as HostError,
    att::{AttClient, AttReq},
    attribute::Service as NewService,
    config::CLIENT_ATT_TABLE_SIZE,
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
/// Bluetooth does not let the handle of Service Changed move. Returns the place for the hash.
fn add_own<'d, const N: usize>(
    table: &mut Table<'d, N>,
    name: &'d str,
) -> Characteristic<[u8; 16]> {
    // The same as TrouBLE makes.
    let mut access = table.add_service(NewService::new(service::GAP));
    access.add_characteristic_ro(characteristic::DEVICE_NAME, name);
    access.add_characteristic_ro(characteristic::APPEARANCE, &appearance::UNKNOWN);
    access.add_characteristic_ro(characteristic::CENTRAL_ADDRESS_RESOLUTION, &1u8);

    // With this service empty, a phone may believe that the layout never changes, and keep it for ever.
    // Service Changed says that it can change. Nothing is ever sent, because the layout stays the same
    // while the program runs, and without stored keys nobody knows which phones have an older one.
    let mut attributes = table.add_service(NewService::new(service::GATT));
    let every_handle = [1, 0, 0xFF, 0xFF];
    let changed = characteristic::SERVICE_CHANGED;
    attributes.add_characteristic_small(changed, [CharacteristicProp::Indicate], every_handle);
    // A phone that remembers the hash of a layout can see whether this is still the same one.
    let hash = characteristic::DATABASE_HASH;
    let hash = attributes.add_characteristic_small(hash, [CharacteristicProp::Read], [0; 16]);
    let hash = hash.build();
    debug_assert_eq!(table.len(), OWN_ENTRIES);
    hash
}

/// How many entries the table of a device needs.
#[doc(hidden)]
pub const fn entries<S: Services>() -> usize {
    OWN_ENTRIES + S::ENTRIES
}

/// The services and the table, whose size is no part of the type of a [`Device`].
trait Offer {
    fn set(&self, at: &Characteristic<[u8]>, bytes: &[u8]) -> Result<(), HostError>;
    fn check(&self, handle: u16, bytes: &[u8]) -> Option<bool>;
    fn serve<'a>(&'a self, to: Connection<'a, Pool>) -> Result<Gatt<'a>, HostError>;
}
type Gatt<'a> = GattConnection<'a, 'a, Pool>;

struct Offered<'d, S, const N: usize, const C: usize> {
    services: S,
    server: Server<'d, N, C>,
}

impl<S: Services, const N: usize, const C: usize> Offer for Offered<'_, S, N, C> {
    fn set(&self, at: &Characteristic<[u8]>, bytes: &[u8]) -> Result<(), HostError> {
        self.server.table().set(at, bytes)
    }
    fn check(&self, handle: u16, bytes: &[u8]) -> Option<bool> {
        self.services.check(handle, bytes)
    }
    fn serve<'a>(&'a self, to: Connection<'a, Pool>) -> Result<Gatt<'a>, HostError> {
        // The host knows phones by their address only. If this one was here before, and the program still has
        // that `Phone`, both would share one list of subscriptions, and lose it with the older one.
        if self.server.get_client_att_table(&to).is_some() {
            return Err(HostError::Busy);
        }
        to.with_attribute_server(&self.server)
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
                && let Ok(gatt) = self.offer.serve(connection)
            {
                let offer = self.offer;
                return Ok(Phone { gatt, offer });
            }
        }
    }

    /// Ends connections that nobody asked for: the phone came while `advertise` was given up.
    fn turn_away(&self) {
        if let Ok(mut peripheral) = self.advertise.try_lock() {
            drop(peripheral.try_accept());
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
    /// near can pair. The device keeps no keys, so a phone has to pair again on each connection.
    pub fn allow_pairing_until(&self, end: Instant) {
        self.hci.allow_pairing_until(end);
    }
}

/// A phone, or whatever else has connected. Dropping it ends the connection.
pub struct Phone<'a> {
    gatt: Gatt<'a>,
    offer: &'a dyn Offer,
}

/// What a phone does.
#[non_exhaustive]
pub enum Event<'a> {
    /// It writes a value. The device takes it if this is dropped, but see [`Write::accept`].
    Write(Write<'a>),
    /// It has paired, and the connection is encrypted.
    Paired,
    /// It tried to pair during the time for it, and that did not work. The connection may go on.
    PairingFailed,
    /// The connection has ended. Nothing comes after this. Drop the [`Phone`] now: the same phone cannot
    /// come back before that.
    Disconnected(Reason),
}

impl<'a> Phone<'a> {
    /// Waits for the next event. Reads and subscriptions are answered in here, so a program has to call
    /// this again and again, even if it does not care about events.
    ///
    /// It can be given up while it waits, for example with `select`, and loses nothing. Only with many
    /// notifications still on their way, an answer to the phone can get lost.
    ///
    /// After a long pause between two calls, [`Event::Paired`] and [`Event::PairingFailed`] can be missing,
    /// and the end can have the reason [`Reason::UNKNOWN`]. The end itself is never missing.
    pub async fn next(&self) -> Event<'a> {
        loop {
            // The host keeps only two events, and forgets the end if there is no room for it. So this looks at
            // the connection too, but only when no event is left. While one can still get lost, there are
            // others, and they wake this task.
            let ended = poll_fn(|_| match self.gatt.raw().is_connected() {
                true => Poll::Pending,
                false => Poll::Ready(()),
            });
            let event = match select(self.gatt.next(), ended).await {
                Either::First(event) => event,
                Either::Second(()) => return Event::Disconnected(Reason::UNKNOWN),
            };
            let event = match event {
                GattConnectionEvent::Disconnected { reason } => {
                    return Event::Disconnected(Reason(reason.into_inner()));
                }
                GattConnectionEvent::PairingComplete { .. } => return Event::Paired,
                GattConnectionEvent::PairingFailed(_) => return Event::PairingFailed,
                GattConnectionEvent::Gatt { event } => event,
                _ => continue,
            };
            let reply = match event {
                GattEvent::Write(write) => {
                    let handle = write.handle();
                    let check = |_, bytes: &[u8]| (self.offer.check(handle, bytes), bytes.len());
                    match write.with_data(check) {
                        (Some(true), _) => return Event::Write(Write(write)),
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
            send(reply).await;
        }
    }

    /// Changes what phones read, and sends it to this one if it has subscribed. Says whether it was sent.
    /// That does not mean that it has arrived.
    pub async fn notify<T: AsGatt>(&self, value: &Value<T>, new: &T) -> Result<bool, Error> {
        let bytes = new.as_gatt();
        if bytes.len() > self.longest() {
            return Err(Error::TooLong);
        }
        value.at.notify_raw(&self.gatt, bytes, true).await?;
        Ok(value.at.should_notify(&self.gatt))
    }

    /// The most bytes that a notification to this phone can hold. It is 20 until the phone has asked for
    /// more, which most do right after they connect, and 248 at most.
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

async fn send(reply: Result<Reply<'_, Pool>, HostError>) {
    // It fails if the memory for packets is full. The phone gets no answer then, and gives up.
    if let Ok(reply) = reply {
        reply.send().await;
    }
}

/// A phone writes a value.
pub struct Write<'a>(WriteEvent<'a, 'a, Pool>);

impl Write<'_> {
    /// What it writes, if it is to this value.
    pub fn get<T: FromGatt>(&self, value: &Value<T>) -> Option<T> {
        let same = self.0.handle() == value.at.handle;
        let read = || self.0.with_data(|_, bytes| T::from_gatt(bytes).ok());
        same.then(read).flatten()
    }

    /// From now on, phones read what this one has written. Tells the phone, if it wants an answer. Dropping
    /// the event does the same, but cannot wait for a place among the packets on their way.
    pub async fn accept(self) {
        send(self.0.accept()).await;
    }

    /// The value stays as it was. Tells the phone that it is not allowed, if it wants an answer.
    pub async fn refuse(self) {
        send(self.0.reject(AttErrorCode::VALUE_NOT_ALLOWED)).await;
    }
}

/// Why a connection has ended: a number from the Bluetooth standard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reason(pub u8);

impl Reason {
    /// The program was too slow to find out.
    pub const UNKNOWN: Self = Self(0x1F);

    /// Neither side wanted it, for example because the phone is too far away. An unknown reason does not
    /// count.
    pub fn is_lost(self) -> bool {
        // Ended by the phone, in three ways, or by us.
        !(0x13..=0x16).contains(&self.0) && self != Self::UNKNOWN
    }
}

/// Runs a device until `work` returns or the radio fails. The decorator gives the right sizes: `N` entries,
/// `B` bytes and `C` connections.
#[doc(hidden)]
pub async fn run<S, L, R, W, const N: usize, const B: usize, const C: usize>(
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
    }
    let hci = &Hci::new(bluetooth.0).without_answers();
    // No channels beside the one for values. The last number is for keys, which are only there for as long
    // as the connection.
    let mut resources: HostResources<_, Pool, C, 0, 1, C> = HostResources::new();
    let stack = trouble_host::new(Controller::<L>::new(hci), &mut resources).build();

    let mut store = [0; B];
    let mut store = &mut store[..];
    let mut table = Table::<N>::new();
    let hash = add_own(&mut table, S::NAME);
    let services = S::build(&mut table, &mut store);
    table.set(&hash, &table.hash().to_le_bytes())?;
    let offered = Offered::<_, N, C> {
        services,
        server: Server::new(table),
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
        let result = work.as_mut().poll(cx);
        device.turn_away();
        result
    });
    match select(host, work).await {
        Either::First(ended) => Err(ended
            .err()
            .map_or(Error::Host(HostError::Other), Error::from)),
        Either::Second(result) => Ok(result),
    }
}
