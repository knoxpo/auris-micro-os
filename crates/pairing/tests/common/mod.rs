//! A device with simulated flash. The flash is that of the tests of `crates/storage`.
#![allow(dead_code, reason = "each test file uses a part")]

pub mod app;
pub mod cases;
#[path = "../../../storage/tests/sim/mod.rs"]
pub mod sim;

use std::{
    collections::HashMap,
    ops::Range,
    sync::{LazyLock, Mutex},
};

use auris_chip_esp32::layout::{self, FlashLayout};
use auris_pairing::*;
use auris_storage::{Error, Key, Kind, Layout, Owner, SYSTEM_OWNERS, Storage};
use sim::{PowerCut, START, Sim};

pub const PROFILES: [FlashLayout; 3] = [layout::MICRO, layout::LITE_1M, layout::LITE_512K];

/// Of the product, whose settings a factory reset clears.
const OWN: Owner = Owner::new(1, 1);
pub const PRODUCT: Key = Key::setting(OWN, 1, 1);
/// Written here once more, because a change of it would lose what devices hold.
const COUNT: Key = Key::setting(Owner::new(SYSTEM_OWNERS + 2, 1), 1, 1);
/// As in `crates/ota`.
pub const EPOCH: Key = Key::setting(Owner::new(SYSTEM_OWNERS + 1, 1), 1, 8);

pub type Outcome = Result<(), Error<PowerCut>>;

/// All phones in this flash. Only for tests: it leaves copies of their keys on the stack.
pub fn phones(
    storage: &Storage,
    flash: &mut Sim,
) -> Result<[Option<Phone>; PHONES], Error<PowerCut>> {
    let mut phones = [const { None }; PHONES];
    read_phones(storage, flash, &mut phones).map(|()| phones)
}

pub fn id(n: u8) -> PhoneId {
    app::id(n)
}

/// The Bluetooth keys of a phone.
pub fn bond(n: u8) -> [u8; 40] {
    [n ^ 0xAA; 40]
}

/// The key that this phone has. It is that of its first proof, and the same after each other one.
pub fn key(n: u8) -> [u8; 32] {
    static KEYS: LazyLock<Mutex<HashMap<u8, [u8; 32]>>> = LazyLock::new(Mutex::default);
    let mut keys = KEYS.lock().unwrap();
    *keys.entry(n).or_insert_with(|| {
        let mut d = Device::new(&layout::LITE_512K);
        assert_eq!(d.pair(n), Ok(Role::Owner));
        let [Some(phone), ..] = phones(&d.storage, &mut d.flash).unwrap() else {
            panic!("it is not stored");
        };
        phone.key
    })
}

/// The factory reset of the product.
pub fn clear(storage: &mut Storage, flash: &mut Sim) -> Outcome {
    storage.clear_owner(flash, Kind::Setting, OWN.id)
}

pub fn empty(profile: &FlashLayout) -> (Sim, Layout) {
    let (region, sector) = (profile.settings, profile.boot.sector_size);
    let layout = Layout::new(region, sector);
    (Sim::around(region, sector as usize), layout)
}

pub struct Device {
    id: DeviceId,
    pub flash: Sim,
    layout: Layout,
    pub storage: Storage,
    pub pairing: Pairing,
    pub now: u64,
}

pub fn devices() -> impl Iterator<Item = Device> {
    PROFILES.iter().map(Device::new)
}

impl Device {
    pub fn new(profile: &FlashLayout) -> Self {
        Self::with_id(profile, *app::DEVICE)
    }

    pub fn with_id(profile: &FlashLayout, id: [u8; 16]) -> Self {
        let (flash, layout) = empty(profile);
        let id = DeviceId::from_random(id).unwrap();
        Self::on_as(flash, layout, id).unwrap_or_else(|(e, _)| panic!("{e:?}"))
    }

    /// The start of a device with this flash.
    pub fn on(flash: Sim, layout: Layout) -> Result<Self, (Error<PowerCut>, Box<Sim>)> {
        Self::on_as(flash, layout, DeviceId::from_random(*app::DEVICE).unwrap())
    }

    fn on_as(
        mut flash: Sim,
        layout: Layout,
        id: DeviceId,
    ) -> Result<Self, (Error<PowerCut>, Box<Sim>)> {
        // Not at 0, as after a real start.
        let now = 1_000;
        let mut open = || {
            let mut storage = Storage::open(&mut flash, &layout)?;
            let pairing = Pairing::open(&mut storage, &mut flash, id, now, clear)?;
            Ok((storage, pairing))
        };
        match open() {
            Ok((storage, pairing)) => Ok(Self {
                id,
                flash,
                layout,
                storage,
                pairing,
                now,
            }),
            Err(e) => Err((e, Box::new(flash))),
        }
    }

    pub fn try_restart(&self, flash: Sim) -> Result<Self, (Error<PowerCut>, Box<Sim>)> {
        Self::on_as(flash, self.layout, self.id)
    }

    pub fn restart(&mut self) {
        *self = self.with(self.flash.clone());
    }

    /// The same device after a start with this flash.
    pub fn with(&self, flash: Sim) -> Self {
        let next = self.try_restart(flash);
        next.unwrap_or_else(|(e, _)| panic!("{e:?}"))
    }

    pub fn check(&mut self) -> Result<(), Refusal> {
        self.check_at(None)
    }

    /// Bluetooth says that the known phone in this place has the same address.
    pub fn check_at(&mut self, taken: Option<usize>) -> Result<(), Refusal> {
        let (storage, flash) = (&self.storage, &mut self.flash);
        self.pairing.check(storage, flash, None, taken, self.now)
    }

    /// As [`Device::check_at`], and then the share comes.
    pub fn start_at(&mut self, connection: u32, taken: usize, n: u8) -> Result<(), Refusal> {
        let place = (&mut self.storage, &mut self.flash);
        let taken = Some(taken);
        app::start_at(
            &mut self.pairing,
            place,
            connection,
            (None, taken),
            n,
            self.now,
        )
    }

    /// The share of this phone comes.
    pub fn start(&mut self, connection: u32, n: u8) -> Result<(), Refusal> {
        self.start_as(connection, None, n)
    }

    pub fn start_as(
        &mut self,
        connection: u32,
        known: Option<PhoneId>,
        n: u8,
    ) -> Result<(), Refusal> {
        let place = (&mut self.storage, &mut self.flash);
        app::start(&mut self.pairing, place, connection, known, n, self.now)
    }

    /// The rest of its proof. It takes no time, but the answer of the device does not leave before its time.
    pub fn finish(&mut self, connection: u32, n: u8) -> Result<Role, Refusal> {
        let place = (&mut self.storage, &mut self.flash);
        let now = self.now;
        let paired = app::finish(&mut self.pairing, place, connection, n, &bond(n), now)?;
        Ok(paired.role())
    }

    /// The phone does not know the code, and sends something else in place of the last message.
    pub fn fail(&mut self, connection: u32) {
        let (storage, flash) = (&mut self.storage, &mut self.flash);
        let wrong = [CODE_CONFIRM; 33];
        let (bond, now) = (bond(0), self.now);
        let pairing = &mut self.pairing;
        let result = pairing.finish(storage, flash, connection, &wrong, &bond, &mut None, now);
        assert_eq!(result.unwrap_err(), Refusal::NotProved);
    }

    /// The button and a right code.
    pub fn pair(&mut self, n: u8) -> Result<Role, Refusal> {
        self.now += LONGEST_WAIT_MS;
        self.pairing.button(self.now);
        self.start(n.into(), n)?;
        self.finish(n.into(), n)
    }

    pub fn forget_others(&mut self, owner: &PhoneId) -> Result<(), Refusal> {
        self.pairing
            .forget_others(&mut self.storage, &mut self.flash, owner)
    }

    pub fn reset(&mut self) -> Outcome {
        self.pairing
            .reset(&mut self.storage, &mut self.flash, clear)
    }

    /// The first number of each phone, and its role. Fails if any of its bytes is wrong.
    pub fn phones(&mut self) -> Vec<(u8, Role)> {
        let phones = phones(&self.storage, &mut self.flash).unwrap();
        let all = phones.into_iter().flatten().map(|phone| {
            let n = phone.bond[0] ^ 0xAA;
            assert_eq!((phone.id, phone.key, phone.bond), (id(n), key(n), bond(n)));
            (n, phone.role)
        });
        all.collect()
    }

    fn setting(&mut self, key: &Key) -> Option<u8> {
        let value = self.storage.get(&mut self.flash, key, &mut [0]).unwrap()?[0];
        Some(value)
    }

    pub fn count(&mut self) -> Option<u8> {
        self.setting(&COUNT)
    }

    pub fn product(&mut self) -> Option<u8> {
        self.setting(&PRODUCT)
    }

    pub fn set_name(&mut self, name: &str) -> Result<(), Refusal> {
        set_name(&mut self.storage, &mut self.flash, name)
    }

    pub fn name(&mut self) -> Option<String> {
        let mut buf = [0; NAME_MAX];
        let name = name(&self.storage, &mut self.flash, &mut buf).unwrap();
        name.map(str::to_string)
    }

    fn sectors(&self, kind: Kind) -> Range<usize> {
        // The last quarter is for pairing keys, as docs/storage.md says.
        let end = self.flash.data.len() - 0x1000;
        let split = end - (end - START) / 4;
        match kind {
            Kind::Setting => START..split,
            Kind::Pairing => split..end,
        }
    }

    pub fn settings(&self) -> Range<usize> {
        self.sectors(Kind::Setting)
    }

    pub fn pairing_keys(&self) -> Range<usize> {
        self.sectors(Kind::Pairing)
    }

    fn filler(n: u16) -> [Key; 2] {
        let owner = Owner::new(2, 1);
        [Key::setting(owner, n, 256), Key::pairing(owner, n, 256)]
    }

    /// Stores values of the program until there is no room. Returns how many of each kind.
    pub fn fill(&mut self, length: usize) -> [usize; 2] {
        [0, 1].map(|kind| {
            let more = |n: &u16| {
                let key = &Self::filler(*n)[kind];
                let value = &[*n as u8; 256][..length];
                self.storage.set(&mut self.flash, key, value).is_ok()
            };
            (0..).take_while(more).count()
        })
    }

    /// How many of these are still there.
    pub fn filled(&mut self, length: usize) -> [usize; 2] {
        [0, 1].map(|kind| {
            let there = |n: &u16| {
                let mut buf = [0; 256];
                let key = &Self::filler(*n)[kind];
                let value = self.storage.get(&mut self.flash, key, &mut buf).unwrap();
                value == Some(&[*n as u8; 256][..length])
            };
            (0..).take_while(there).count()
        })
    }
}
