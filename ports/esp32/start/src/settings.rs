//! The one owner of the settings in flash. The program, its shell and its updates all come here.
//!
//! It opens only the settings, and never the pairing keys beside them. So nothing that goes through here can show or
//! change one.

use auris_boot::{RegionError, RegionFlash};
use auris_chip_esp32::{
    LAYOUT, SETTINGS,
    flash::{FlashError, RomFlash},
};
use auris_kernel::{Deadline, Duration, Mutex, ThreadCx};
use auris_kernel_esp32::flash::WindowedFlash;
use auris_storage::{Key, Layout, Storage, typed};

pub type Error = auris_storage::Error<RegionError<FlashError>>;
type Place<'a, 'b> = RegionFlash<'a, WindowedFlash<'b>, &'a mut dyn FnMut()>;

/// Opened by the first who needs it. It knows where each value is, so a second one would miss what this one
/// writes.
static STORE: Mutex<Option<Storage>> = Mutex::new(None);

/// Less urgent threads run between two sectors, so that a supervisor hears from them.
const PAUSE: Duration = Duration::from_millis(2);

/// Lets one thread at a time use the settings. On a new device, the first call prepares them, with up to 12
/// erases.
pub(crate) fn with<R>(
    cx: &ThreadCx,
    work: impl FnOnce(&mut Storage, &mut Place) -> Result<R, Error>,
) -> Result<R, Error> {
    let mut store = match STORE.lock(cx, Deadline::NEVER) {
        Ok(store) => store,
        Err(_) => unreachable!("it waits for as long as it takes"),
    };
    // SAFETY: every other user of flash goes through a `WindowedFlash` too.
    let mut flash = WindowedFlash::new(cx, unsafe { RomFlash::new() });
    let mut pause = || cx.sleep(PAUSE);
    let mut place = RegionFlash::new(
        &mut flash,
        SETTINGS,
        LAYOUT.sector_size,
        &mut pause as &mut dyn FnMut(),
    );
    if store.is_none() {
        open(&mut store, &mut place)?;
    }
    match &mut *store {
        Some(store) => work(store, &mut place),
        None => unreachable!("it is open"),
    }
}

/// By itself, so that its stack is free again before the work begins.
#[inline(never)]
fn open(store: &mut Option<Storage>, flash: &mut Place) -> Result<(), Error> {
    let places = Layout {
        pairing: None,
        ..const { Layout::new(SETTINGS, LAYOUT.sector_size) }
    };
    *store = Some(Storage::open(flash, &places)?);
    Ok(())
}

/// Returns the length of what it read.
#[inline(never)]
pub fn read(cx: &ThreadCx, key: &Key, to: &mut [u8]) -> Result<Option<usize>, Error> {
    with(cx, |store, flash| {
        Ok(store.get(flash, key, to)?.map(<[u8]>::len))
    })
}

/// For the settings of the program only, because it may clear them all, see [`typed::store`].
#[inline(never)]
pub fn write(cx: &ThreadCx, key: &Key, value: &[u8]) -> Result<(), Error> {
    with(cx, |store, flash| typed::store(store, flash, key, value))
}

/// As [`write`].
#[inline(never)]
pub fn remove(cx: &ThreadCx, key: &Key) -> Result<(), Error> {
    with(cx, |store, flash| typed::remove(store, flash, key))
}
