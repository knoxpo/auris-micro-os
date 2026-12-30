//! The device, written as a program would write it.

use std::{
    cell::{Cell, RefCell},
    future::pending,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    sync::atomic::{AtomicU64, Ordering::SeqCst},
};

use auris::{
    bluetooth::{self, __private::Services, Bluetooth, Device},
    connect::{
        Asked, Connect, Desk, DeviceId, Door, Ended, News, Next,
        protocol::auris::{Device as About, Reason, Request, Role},
    },
    embassy_futures::{
        join::{join_array, join3},
        select::{Either, Either4, select, select4},
    },
    embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal},
    embassy_time::{Duration, Instant, Timer},
};
use auris_boot::Flash;
use auris_chip_esp32::layout::LITE_512K;
use auris_pairing::{Phone, read_phones};
use auris_storage::{Error, Layout, Owner, Storage};

use super::{
    air::{Air, Controller},
    fan::Fan,
    flash::{Damage, PowerCut, Sim},
    label, sim,
};

/// A schema with commands for users and for the owner.
#[rustfmt::skip]
#[allow(dead_code)]
#[path = "../../../protocol/tests/everything/messages.rs"]
pub mod messages;

pub const DEVICE_ID: [u8; 16] = *b"0123456789abcdef";
/// A piece of the long calculation, at the most that was estimated for the ESP32.
pub const PIECE_US: u64 = 90_000;
const SECTOR: u32 = LITE_512K.boot.sector_size;
pub const LAYOUT: Layout = Layout::new(LITE_512K.settings, SECTOR);
/// A setting of the product, which a factory reset removes.
const SETTING: auris_storage::Key = auris_storage::Key::setting(Owner::new(2, 1), 0, 1);

type Wake<T> = Signal<CriticalSectionRawMutex, T>;

/// Flash that can lose its power. Nothing that comes after that happens any more.
pub struct Disk {
    pub sim: Sim,
    last: usize,
}

impl Disk {
    pub fn new() -> Self {
        Self::on(Sim::around(LITE_512K.settings, SECTOR as usize))
    }

    fn on(mut sim: Sim) -> Self {
        sim.left = None;
        Self { sim, last: 0 }
    }

    fn begin(&mut self) {
        if let Some(cut) = CUT_AFTER.lock().unwrap().take() {
            self.sim.left = Some(cut);
        }
    }

    fn done(&mut self, result: Result<(), PowerCut>) -> Result<(), PowerCut> {
        sim::busy(FLASH_US.load(SeqCst));
        if result.is_err() && self.sim.left.is_some() {
            resume_unwind(Box::new(PowerCut));
        }
        self.last = self.sim.operations;
        result
    }

    /// Everything that is stored of phones.
    pub fn phones(&self) -> Vec<Phone> {
        let mut sim = self.sim.clone();
        sim.left = None;
        let storage = Storage::open(&mut sim, &LAYOUT).unwrap();
        let mut phones = [const { None }; auris_pairing::PHONES];
        read_phones(&storage, &mut sim, &mut phones).unwrap();
        phones.into_iter().flatten().collect()
    }
}

impl Clone for Disk {
    fn clone(&self) -> Self {
        Self::on(self.sim.clone())
    }
}

impl Flash for Disk {
    type Error = PowerCut;
    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), PowerCut> {
        self.sim.read(offset, buf)
    }
    fn program(&mut self, offset: u32, data: &[u8]) -> Result<(), PowerCut> {
        self.begin();
        let result = self.sim.program(offset, data);
        self.done(result)
    }
    fn erase_sector(&mut self, offset: u32) -> Result<(), PowerCut> {
        self.begin();
        let result = self.sim.erase_sector(offset);
        self.done(result)
    }
}

/// What the thread of the door gets for one run of the device.
struct Job {
    desk: &'static Desk,
    disk: Disk,
}

static JOB: Wake<Job> = Signal::new();
/// The flash, and whether the power has gone.
static BACK: Wake<Disk> = Signal::new();
static CUT: Wake<()> = Signal::new();
static STOP: Wake<()> = Signal::new();
static BUTTON: Wake<()> = Signal::new();
static PRESSED: Wake<()> = Signal::new();
static RESET: Wake<()> = Signal::new();
static RESET_DONE: Wake<()> = Signal::new();
static NEWS: std::sync::Mutex<Vec<News>> = std::sync::Mutex::new(Vec::new());
/// How long flash needs for each write and each erase, in microseconds.
pub static FLASH_US: AtomicU64 = AtomicU64::new(0);
/// The door gets no time for so long after its next step, once. For example because a thread between works.
pub static LATE_US: AtomicU64 = AtomicU64::new(0);
/// The power goes after so many writes and erases from now on.
pub static CUT_AFTER: std::sync::Mutex<Option<(usize, Damage)>> = std::sync::Mutex::new(None);
static RANDOM: AtomicU64 = AtomicU64::new(1);

/// The same numbers each time, but none twice.
fn random(to: &mut [u8]) -> bool {
    let mut rng = super::flash::Rng(RANDOM.fetch_add(1, SeqCst) << 20);
    to.copy_from_slice(&rng.bytes(to.len()));
    true
}

fn clear(storage: &mut Storage, flash: &mut Disk) -> Result<(), Error<PowerCut>> {
    storage.remove(flash, &SETTING)
}

/// The thread of the door, for one device after the other.
pub async fn doors() -> ! {
    loop {
        let Job { desk, mut disk } = JOB.wait().await;
        if door(desk, &mut disk).await.is_err() {
            CUT.signal(());
            STOP.wait().await;
        }
        BACK.signal(disk);
    }
}

/// The program of the door. An error is the end of the power.
async fn door(desk: &'static Desk, disk: &mut Disk) -> Result<(), ()> {
    let cut = |gone: Box<dyn std::any::Any + Send>| {
        if gone.downcast_ref::<PowerCut>().is_none() {
            resume_unwind(gone);
        }
    };
    let id = DeviceId::from_random(DEVICE_ID).unwrap();
    let open = AssertUnwindSafe(|| {
        let mut storage = Storage::open(disk, &LAYOUT).unwrap();
        let door = Door::open(desk, &mut storage, disk, id, label::record(), clear).unwrap();
        (storage, door)
    });
    let (mut storage, mut door) = catch_unwind(open).map_err(cut)?;
    loop {
        match select4(door.wait(), BUTTON.wait(), RESET.wait(), STOP.wait()).await {
            Either4::First(()) => {}
            Either4::Second(()) => {
                door.button();
                PRESSED.signal(());
            }
            Either4::Third(()) => {
                let reset = door.reset(&mut storage, disk, clear);
                CatchUnwind(Box::pin(reset)).await.map_err(cut)?.unwrap();
                RESET_DONE.signal(());
            }
            Either4::Fourth(()) => return Ok(()),
        }
        let step = AssertUnwindSafe(|| door.step(&mut storage, disk, random));
        let before = Instant::now();
        let news = catch_unwind(step).map_err(cut)?;
        let took = before.elapsed().as_micros();
        assert!(
            took == 0 || FLASH_US.load(SeqCst) > 0,
            "only this takes time here"
        );
        NEWS.lock().unwrap().extend(news);
        sim::busy(PIECE_US + LATE_US.swap(0, SeqCst));
    }
}

struct CatchUnwind<F>(F);
impl<F: Future + Unpin> Future for CatchUnwind<F> {
    type Output = std::thread::Result<F::Output>;
    fn poll(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Self::Output> {
        let poll = AssertUnwindSafe(|| std::pin::Pin::new(&mut self.0).poll(cx));
        match catch_unwind(poll) {
            Ok(poll) => poll.map(Ok),
            Err(gone) => std::task::Poll::Ready(Err(gone)),
        }
    }
}

#[bluetooth::device(name = "Secured", connections = crate::CONNECTIONS, remember)]
pub struct Secured {
    connect: Connect,
}

/// The same after an update of the program, which has one more service.
#[bluetooth::device(name = "Secured", connections = crate::CONNECTIONS, remember)]
struct Updated {
    connect: Connect,
    #[allow(dead_code, reason = "phones only see that it is there")]
    battery: Battery,
}

#[bluetooth::service(uuid = 0x180F)]
struct Battery {
    #[value(uuid = 0x2A19, read, initial = 42)]
    level: u8,
}

/// What the program did for a phone, and the role that the phone had.
pub type Did = (Role, &'static str);

pub struct World<'w> {
    pub air: &'static Air,
    connect: &'w Connect,
    desk: &'static Desk,
    /// The product, if it has state and leases. Otherwise [`World::serve`] answers for one that has nothing.
    pub fan: Option<&'static Fan>,
    presses: Cell<bool>,
    pub did: RefCell<Vec<Did>>,
    ended: RefCell<Vec<Ended>>,
    /// The program sends a reading every 20 milliseconds.
    pub reads: Cell<bool>,
    /// The program only waits for the session, as in the example `connect`. Otherwise it looks at other things every 20
    /// milliseconds, and gives up what the session waits for.
    pub only_waits: Cell<bool>,
    /// The program does not call the session of these connections any more.
    pub sleeps: Cell<bool>,
    /// The same for the connections of users only.
    pub sleeps_for_users: Cell<bool>,
}

impl World<'_> {
    /// Somebody presses the button at the device.
    pub async fn button(&self) {
        while self.presses.replace(true) {
            Timer::after_millis(1).await;
        }
        BUTTON.signal(());
        PRESSED.wait().await;
        self.presses.set(false);
        // Bluetooth hears of it a moment later.
        Timer::after_millis(1).await;
    }

    pub async fn factory_reset(&self) {
        RESET.signal(());
        RESET_DONE.wait().await;
        // And the program restarts here.
    }

    pub fn news(&self) -> Vec<News> {
        std::mem::take(&mut NEWS.lock().unwrap())
    }

    pub fn did(&self) -> Vec<Did> {
        self.did.take()
    }

    /// How the connections have ended since the last time.
    pub fn ended(&self) -> Vec<Ended> {
        self.ended.take()
    }

    pub fn name(&self) -> String {
        self.desk.name().as_str().into()
    }

    async fn serve<S: Services>(&self, device: &Device<'_, S, Controller<'static>>) {
        if let Some(fan) = self.fan {
            fan.serve(device, self.connect, self.desk).await;
        }
        loop {
            let phone = device.advertise().await.unwrap();
            let mut session = self.connect.session(phone, messages::VERSION, self.desk);
            let ended = loop {
                while self.sleeps.get()
                    || self.sleeps_for_users.get() && session.connection().role() == Role::User
                {
                    Timer::after_millis(1).await;
                }
                let other = async {
                    match self.only_waits.get() {
                        true => pending().await,
                        false => Timer::after_millis(20).await,
                    }
                };
                let next = match select(session.next(), other).await {
                    Either::First(next) => next,
                    Either::Second(()) => {
                        if self.reads.get() {
                            let reading = [0x42, 1, 0, 0, READING];
                            let _ = session.telemetry(|_, out| {
                                out[..5].copy_from_slice(&reading);
                                Ok::<_, ()>(Some(&out[..5]))
                            });
                        }
                        continue;
                    }
                };
                match next {
                    Next::Message => {}
                    Next::Ended(ended) => break ended,
                    Next::Sent | Next::Write(_) => continue,
                }
                let (ticket, what) = match session.receive::<messages::Command>(|_| None) {
                    None => continue,
                    Some(Asked::Auris(ticket, Request::GetDevice(_))) => {
                        let role = session.connection().role();
                        self.did.borrow_mut().push((role, "device"));
                        let name = self.name();
                        let about = About {
                            id: DEVICE_ID,
                            product: "test",
                            name: &name,
                            firmware: [0, 1, 0],
                        };
                        let written = session.write(|connection, out| {
                            connection.reply(ticket, &about, out).map(Some)
                        });
                        assert!(written.unwrap(), "no room for an answer");
                        continue;
                    }
                    Some(Asked::Auris(ticket, _)) => (ticket, "auris"),
                    Some(Asked::Product(ticket, messages::Command::Grown(_))) => (ticket, "grown"),
                    Some(Asked::Product(ticket, messages::Command::Nothing(_))) => {
                        (ticket, "nothing")
                    }
                    Some(Asked::Product(ticket, _)) => (ticket, "other"),
                };
                let role = session.connection().role();
                self.did.borrow_mut().push((role, what));
                // Any answer will do. This reason says that the phone was allowed to ask.
                let answer = session.connection().refuse(ticket, Reason::NotNow, 0);
                assert!(session.answer(&answer.unwrap()));
            };
            assert_eq!(session.connection().role(), Role::None);
            assert!(session.connection().has_ended());
            self.ended.borrow_mut().push(ended);
        }
    }
}

pub const READING: u8 = 0x5C;

/// The device runs from its start until `work` is done, or until the power goes. `work` plays the phones. Gives back
/// the flash, and whether `work` came to its end.
pub async fn device(
    disk: Disk,
    air: &'static Air,
    work: impl AsyncFnOnce(&World<'_>),
) -> (Disk, bool) {
    device_with(disk, air, None, work).await
}

/// The same with a product.
pub async fn device_with(
    disk: Disk,
    air: &'static Air,
    fan: Option<&'static Fan>,
    work: impl AsyncFnOnce(&World<'_>),
) -> (Disk, bool) {
    let desk = start(disk);
    let bluetooth = Bluetooth::new(air.controller(0));
    let all = async |device: &Device<'_, Secured, _>| {
        all(device, &device.connect, desk, air, fan, work).await
    };
    let is_done = Box::pin(Secured::run(bluetooth, all)).await;
    stop(is_done.expect("the host of the device has ended")).await
}

/// The same with [`Updated`].
pub async fn updated(
    disk: Disk,
    air: &'static Air,
    work: impl AsyncFnOnce(&World<'_>),
) -> (Disk, bool) {
    let desk = start(disk);
    let bluetooth = Bluetooth::new(air.controller(0));
    let all = async |device: &Device<'_, Updated, _>| {
        all(device, &device.connect, desk, air, None, work).await
    };
    let is_done = Box::pin(Updated::run(bluetooth, all)).await;
    stop(is_done.expect("the host of the device has ended")).await
}

fn start(disk: Disk) -> &'static Desk {
    let desk: &'static Desk = Box::leak(Box::new(Desk::new()));
    for wake in [&CUT, &STOP, &BUTTON, &PRESSED, &RESET, &RESET_DONE] {
        wake.reset();
    }
    NEWS.lock().unwrap().clear();
    JOB.signal(Job { desk, disk });
    desk
}

async fn stop(is_done: bool) -> (Disk, bool) {
    STOP.signal(());
    let disk = BACK.wait().await;
    (Disk::on(disk.sim), is_done)
}

async fn all<S: Services>(
    device: &Device<'_, S, Controller<'static>>,
    connect: &Connect,
    desk: &'static Desk,
    air: &'static Air,
    fan: Option<&'static Fan>,
    work: impl AsyncFnOnce(&World<'_>),
) -> bool {
    let world = World {
        air,
        connect,
        desk,
        fan,
        presses: Cell::new(false),
        did: RefCell::default(),
        ended: RefCell::default(),
        reads: Cell::new(false),
        only_waits: Cell::new(false),
        sleeps: Cell::new(false),
        sleeps_for_users: Cell::new(false),
    };
    let run = async {
        desk.ready(device).await;
        let ends = async {
            match fan {
                Some(fan) => fan.stops_without_a_lease().await,
                None => pending().await,
            }
        };
        let phones = [(); crate::CONNECTIONS].map(|()| world.serve(device));
        join3(join_array(phones), desk.keep(device), ends).await;
    };
    let mut is_done = false;
    let work = async {
        work(&world).await;
        is_done = true;
    };
    select(Box::pin(run), select(CUT.wait(), Box::pin(work))).await;
    is_done
}

/// A device that nobody has used, with this controller.
pub async fn fresh(work: impl AsyncFnOnce(&World<'_>)) -> Disk {
    let (disk, is_done) = device(Disk::new(), air(), work).await;
    assert!(is_done);
    disk
}

pub fn air() -> &'static Air {
    Box::leak(Box::new(Air::new(true)))
}

pub async fn pause(ms: u64) {
    Timer::after(Duration::from_millis(ms)).await;
}
