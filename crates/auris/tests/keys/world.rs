//! A device that remembers phones in simulated flash, and phones that keep their keys too. The device is
//! written as a program would write it.

use std::{
    cell::{Cell, RefCell},
    future::poll_fn,
    sync::Mutex,
    task::{Poll, Waker},
};

use auris::{
    bluetooth::{self, Bluetooth, Device, Event, Key, NoKey, PHONES, Phone},
    embassy_futures::{
        join::join3,
        select::{Either, select},
    },
    embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal},
    embassy_time::{Duration, Instant, Timer, with_timeout},
};
use auris_bluetooth::Hci;
use auris_chip_esp32::layout::LITE_512K;
use auris_pairing::Pairing;
use auris_storage::{Error, Layout, Owner, Storage};
use trouble_host::{
    connection::{ConnectConfig, Connection, ConnectionEvent, ScanConfig},
    prelude::*,
};

#[path = "../../../pairing/tests/common/app.rs"]
mod app;

use super::{
    air::{Address as OnAir, Air, Controller, DEVICE, VALUES},
    flash::{PowerCut, Sim},
};

/// How long the flash is busy with one phone.
pub const STORING_MS: u64 = 90;

/// The flash is that of the smallest profile with a radio.
const SECTOR: u32 = LITE_512K.boot.sector_size;

/// What a device keeps while its power is off, and what it reads from that at the start.
pub struct Disk {
    pub flash: Sim,
    storage: Storage,
    pairing: Pairing,
    now: u64,
    setting: u8,
}

impl Disk {
    pub fn new() -> Self {
        Self::on(Sim::around(LITE_512K.settings, SECTOR as usize)).unwrap()
    }

    pub fn on(mut flash: Sim) -> Result<Self, Error<PowerCut>> {
        let mut storage = Storage::open(&mut flash, &Layout::new(LITE_512K.settings, SECTOR))?;
        let clear = |_: &mut Storage, _: &mut Sim| Ok(());
        let pairing = Pairing::open(&mut storage, &mut flash, 0, clear)?;
        Ok(Self {
            flash,
            storage,
            pairing,
            now: 0,
            setting: 0,
        })
    }

    /// The flash after the power has gone, read by a new start.
    pub fn restart(&self) -> Self {
        let mut flash = self.flash.clone();
        flash.left = None;
        Self::on(flash).unwrap()
    }

    /// Everything that the Bluetooth part gets at the start.
    pub fn keys(&mut self) -> [Option<Key>; PHONES] {
        let mut phones = [const { None }; auris_pairing::PHONES];
        auris_pairing::read_phones(&self.storage, &mut self.flash, &mut phones).unwrap();
        phones.map(|phone| phone.and_then(|phone| Key::from_bytes(&phone.bond)))
    }

    /// A program changes a setting of its own. The value from before stays in flash until an erase.
    pub fn change_setting(&mut self) {
        let key = auris_storage::Key::setting(Owner::new(2, 1), 0, 1);
        self.setting = self.setting.wrapping_add(1);
        let changed = self.storage.set(&mut self.flash, &key, &[self.setting]);
        changed.unwrap();
    }

    /// The phone proves the label code. Says whether it is stored.
    pub fn remember(&mut self, number: u8, key: &Key) -> bool {
        self.now += 1_000_000;
        self.pairing.button(self.now);
        let (storage, flash) = (&mut self.storage, &mut self.flash);
        let now = self.now;
        if app::start(&mut self.pairing, (storage, flash), 1, None, number, now).is_err() {
            return false;
        }
        let bond = key.to_bytes();
        app::finish(&mut self.pairing, (storage, flash), 1, number, &bond, now).is_ok()
    }

    /// The owner removes all others.
    pub fn forget_others(&mut self, owner: u8) -> bool {
        let owner = app::id(owner);
        let done = self
            .pairing
            .forget_others(&mut self.storage, &mut self.flash, &owner);
        done.is_ok()
    }
}

/// What the thread for storage has to do, and its answer.
static JOB: Mutex<Option<(Disk, u8, Key)>> = Mutex::new(None);
static DONE: Signal<CriticalSectionRawMutex, (Disk, bool)> = Signal::new();

/// The thread that stores. Flash is slow.
pub fn store(cx: &auris::ThreadCx) {
    loop {
        let job = JOB.lock().unwrap().take();
        if let Some((mut disk, number, key)) = job {
            cx.sleep(auris::Duration::from_millis(STORING_MS));
            let is_stored = disk.remember(number, &key);
            DONE.signal((disk, is_stored));
        }
        cx.sleep(auris::Duration::from_millis(1));
    }
}

#[bluetooth::device(name = "Keys", connections = 3, remember)]
pub struct Keys {
    battery: Battery,
}

/// With short UUIDs, because a phone can only search for the values of those.
#[bluetooth::service(uuid = 0x180F)]
struct Battery {
    #[value(uuid = 0x2A19, read, notify, paired, initial = 42)]
    secret: u8,
    #[value(uuid = 0x2A1A, read, initial = 7)]
    open: u8,
}

pub type KeysDevice<'d> = Device<'d, Keys, Controller<'static>>;

/// What the device has noticed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saw {
    Phone,
    Paired,
    PairingFailed,
    Known(usize),
    /// The phone gets this only after its key is in flash.
    Stored,
    NotStored,
    NoKey(NoKey),
    Subscribed(bool),
    Gone,
}
use Saw::*;

/// The program of the device.
pub struct World<'w, 'd> {
    pub device: &'w KeysDevice<'d>,
    pub air: &'static Air,
    disk: RefCell<Option<Disk>>,
    saw: RefCell<Vec<Saw>>,
    stores: Cell<u8>,
    drops: RefCell<Option<Vec<Waker>>>,
}

impl World<'_, '_> {
    /// What it has noticed since the last time, without the coming and going.
    pub fn saw(&self) -> Vec<Saw> {
        let mut saw = self.saw.take();
        saw.retain(|s| !matches!(s, Phone | Gone | Subscribed(_)));
        saw
    }
    pub fn saw_all(&self) -> Vec<Saw> {
        self.saw.take()
    }
    fn add(&self, what: Saw) {
        self.saw.borrow_mut().push(what);
    }

    /// Somebody presses the button.
    pub fn button(&self) {
        let end = Instant::now() + Duration::from_secs(60);
        self.device.allow_pairing_until(end);
    }
    pub fn close(&self) {
        self.device.allow_pairing_until(Instant::now());
    }

    pub fn with_disk<R>(&self, f: impl FnOnce(&mut Disk) -> R) -> R {
        let mut disk = self.disk.borrow_mut();
        let disk = disk.as_mut().expect("the flash is busy");
        let result = f(disk);
        self.device.know(disk.keys());
        result
    }

    /// The other phones go on meanwhile.
    async fn remember(&self, key: Key) {
        let mut disk = loop {
            match self.disk.take() {
                Some(disk) => break disk,
                None => Timer::after_millis(1).await,
            }
        };
        let number = disk.keys().iter().flatten().count() as u8 + 1;
        *JOB.lock().unwrap() = Some((disk, number, key));
        let (disk, is_stored) = DONE.wait().await;
        self.disk.replace(Some(disk));
        self.with_disk(|_| ());
        self.add(if is_stored { Stored } else { NotStored });
    }

    async fn serve(&self) {
        loop {
            let phone = self.device.advertise().await.unwrap();
            self.add(Phone);
            self.one(&phone).await;
            self.add(Gone);
        }
    }

    /// The program drops every phone that is here.
    pub async fn drop_phones(&self) {
        let waiting = self.drops.take().unwrap();
        waiting.into_iter().for_each(Waker::wake);
        Timer::after_millis(20).await;
        self.drops.replace(Some(Vec::new()));
    }

    async fn one(&self, phone: &Phone<'_>) {
        let secret = &self.device.battery.secret;
        let dropped = || {
            poll_fn(|cx| match &mut *self.drops.borrow_mut() {
                Some(waiting) => {
                    waiting.push(cx.waker().clone());
                    Poll::Pending
                }
                None => Poll::Ready(()),
            })
        };
        loop {
            let event = match select(phone.next(), dropped()).await {
                Either::First(event) => event,
                Either::Second(()) => return,
            };
            match event {
                Event::Disconnected(_) => return,
                Event::PairingFailed => self.add(PairingFailed),
                Event::Paired => {
                    assert_eq!(phone.known(), None);
                    self.add(Paired);
                    match phone.key() {
                        Err(why) => self.add(NoKey(why)),
                        Ok(_) if self.stores.get() == 0 => {}
                        Ok(key) => {
                            self.stores.update(|n| n - 1);
                            self.remember(key).await;
                        }
                    }
                }
                Event::Known(place) => {
                    assert_eq!(phone.known(), Some(place));
                    let stored = phone.key().ok();
                    let disk = self.disk.borrow_mut().as_mut().map(Disk::keys);
                    if let Some(keys) = disk {
                        assert_eq!(keys[place], stored);
                    }
                    self.add(Known(place));
                }
                _ => {}
            }
            let sent = phone.notify(secret, &43).await;
            self.add(Subscribed(matches!(sent, Ok(true))));
        }
    }
}

/// A device with this flash runs from its start until `work` is done. `work` plays the phones. Gives back
/// the flash, as if the power had gone.
pub async fn device(disk: Disk, air: &'static Air, work: impl AsyncFnOnce(&World<'_, '_>)) -> Disk {
    let mut left = None;
    let all = async |device: &KeysDevice<'_>| {
        let world = World {
            device,
            air,
            disk: RefCell::new(Some(disk)),
            saw: RefCell::default(),
            stores: Cell::new(u8::MAX),
            drops: RefCell::new(Some(Vec::new())),
        };
        world.with_disk(|_| ());
        // The host gives the controller the keys for changing addresses only while it does not advertise.
        Timer::after_millis(5).await;
        let serve = join3(world.serve(), world.serve(), world.serve());
        let work = async {
            work(&world).await;
            // It may still have to store something.
            while world.disk.borrow().is_none() {
                Timer::after_millis(1).await;
            }
        };
        select(serve, Box::pin(work)).await;
        left = world.disk.take();
    };
    let bluetooth = Bluetooth::new(air.controller(0));
    Box::pin(Keys::run(bluetooth, all))
        .await
        .expect("the host of the device has ended");
    left.unwrap().restart()
}

type PhoneController = ExternalController<&'static Hci<Controller<'static>>, 1>;
pub type PhoneConnection<'s> = Connection<'s, DefaultPacketPool>;

/// A phone, with what it keeps.
pub struct Person {
    /// Its real address.
    pub own: [u8; 6],
    /// With this, it shows another address each time.
    hides: Option<[u8; 16]>,
    pub wants_to_be_known: Cell<bool>,
    pub key: RefCell<Option<BondInformation>>,
    times: Cell<u8>,
}

impl Person {
    pub fn new(number: u8) -> Self {
        Self {
            own: [number, 0xB0, 0xB1, 0xB2, 0xB3, 0xB4],
            hides: None,
            wants_to_be_known: Cell::new(true),
            key: RefCell::default(),
            times: Cell::new(0),
        }
    }
    /// As an iPhone does.
    pub fn hidden(number: u8) -> Self {
        Self {
            hides: Some([number; 16]),
            ..Self::new(number)
        }
    }

    pub fn hides(&self) -> bool {
        self.hides.is_some()
    }

    fn address(&self) -> OnAir {
        let Some(key) = self.hides else {
            return (false, self.own);
        };
        self.times.update(|n| n + 1);
        (true, super::aes::changing_address(key, self.times.get()))
    }

    /// Connects at the place `side`, does `work`, and disconnects.
    pub async fn meet<R>(
        &self,
        air: &'static Air,
        side: usize,
        work: impl AsyncFnOnce(&PhoneConnection<'_>) -> R,
    ) -> R {
        let me = &air.sides[side];
        me.own.set(self.own);
        me.shown.set(self.address());
        me.deaf.set(false);
        air.values(side);
        // Never freed, because a test ends soon.
        let hci: &'static Hci<_> = Box::leak(Box::new(Hci::new(air.controller(side))));
        hci.allow_pairing_until(Instant::MAX);
        let mut resources: HostResources<_, DefaultPacketPool, 1, 0, 1, 2> = HostResources::new();
        let mut stack = trouble_host::new(PhoneController::new(hci), &mut resources);
        if let Some(key) = self.hides {
            stack = stack.enable_privacy(IdentityResolvingKey::from_le_bytes(key).unwrap());
        }
        let stack = stack.build();
        if let Some(key) = &*self.key.borrow() {
            stack.add_bond_information(key.clone()).unwrap();
        }
        let device = [Address::new(AddrKind::PUBLIC, BdAddr::new(DEVICE))];
        let config = ConnectConfig {
            connect_params: Default::default(),
            scan_config: ScanConfig {
                filter_accept_list: &device,
                ..Default::default()
            },
        };
        let mut runner = stack.runner();
        let all = async {
            let connection = stack.central().connect(&config).await.unwrap();
            let wants = self.wants_to_be_known.get();
            connection.set_bondable(wants).unwrap();
            let result = work(&connection).await;
            connection.disconnect();
            while connection.is_connected() || me.connected.get() {
                Timer::after_millis(1).await;
            }
            // The device hears of it too.
            Timer::after_millis(5).await;
            result
        };
        match Box::pin(select(runner.run(), all)).await {
            Either::First(ended) => panic!("the host of the phone has ended: {ended:?}"),
            Either::Second(result) => result,
        }
    }

    /// Asks for encryption, by pairing if it has no key. Says whether that worked, and keeps a new key.
    pub async fn secure(&self, connection: &PhoneConnection<'_>) -> bool {
        if connection.request_security().is_err() {
            return false;
        }
        let wait = async {
            loop {
                match connection.next().await {
                    ConnectionEvent::PairingComplete { bond, .. } => {
                        if let Some(bond) = bond.filter(|bond| bond.is_bonded) {
                            self.key.replace(Some(bond));
                        }
                        return true;
                    }
                    ConnectionEvent::Encrypted { bond: Some(_), .. } => return true,
                    ConnectionEvent::PairingFailed(_) | ConnectionEvent::Disconnected { .. } => {
                        return false;
                    }
                    _ => {}
                }
            }
        };
        let done = with_timeout(Duration::from_secs(2), wait).await;
        // The device hears of it a little later.
        Timer::after_millis(5).await;
        done.unwrap_or(false)
    }

    /// Connects, asks for encryption, and says whether it can read the value that is only for those.
    pub async fn visit(&self, air: &'static Air, side: usize) -> bool {
        let visit = async |connection: &PhoneConnection<'_>| {
            let is_secure = self.secure(connection).await;
            let reads = reads_secret(air, side).await;
            assert!(is_secure || !reads);
            reads
        };
        self.meet(air, side, visit).await
    }
}

/// Asks the device something on the channel for values.
pub async fn ask(air: &Air, side: usize, question: &[u8]) -> Vec<u8> {
    air.values(side);
    if !air.sides[side].connected.get() {
        return Vec::new();
    }
    air.send(side, VALUES, question);
    // While the device stores the key of this phone, it does not read what the phone asks.
    for _ in 0..3 * STORING_MS {
        Timer::after_millis(1).await;
        let answers = air.values(side);
        if let Some(answer) = answers.into_iter().find(|m| m[0] != 0x1B) {
            return answer;
        }
    }
    Vec::new()
}

pub async fn reads_secret(air: &Air, side: usize) -> bool {
    let answer = ask(air, side, &[8, 1, 0, 0xFF, 0xFF, 0x19, 0x2A]).await;
    assert!(answer.first().is_none_or(|kind| [1, 9].contains(kind)));
    answer.first() == Some(&9)
}

pub async fn reads_open(air: &Air, side: usize) -> bool {
    let answer = ask(air, side, &[8, 1, 0, 0xFF, 0xFF, 0x1A, 0x2A]).await;
    answer.last() == Some(&7)
}
