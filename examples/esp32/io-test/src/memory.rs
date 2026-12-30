//! The I2C device that the chip pretends: `device.rs` of `bus-test`. An interrupt at each edge of the two
//! lines tells it the levels, and its answers go out through the pull of the data pin.

use core::{
    cell::UnsafeCell,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

use auris::{
    ThreadCx,
    embedded_hal::i2c::{Error as _, ErrorKind, I2c as _, NoAcknowledgeSource::Address},
    println,
    wiring::I2cDevice,
};
use auris_chip_esp32::{
    cpu,
    pin::{Edge, Pull, take_edges},
};

use crate::{
    CLOCK, DATA,
    device::Device,
    load::{Load, fill},
};

struct Shared(UnsafeCell<Device>);
// SAFETY: only `on_edge` reaches the content, with interrupts masked, and one core runs.
unsafe impl Sync for Shared {}
static DEVICE: Shared = Shared(UnsafeCell::new(Device::new()));

/// Whether the device lets the data line go.
static FREE: AtomicBool = AtomicBool::new(true);

/// The handler of all pins. In RAM, so that it also comes while threads stand still for the flash.
#[unsafe(link_section = ".rwtext.io_test.on_edge")]
pub fn on_edge() {
    take_edges();
    let (clock, data) = (CLOCK.read(), DATA.read());
    // SAFETY: nothing else uses it.
    let free = cpu::masked(|| unsafe { (*DEVICE.0.get()).on_change(clock, data) });
    if FREE.swap(free, Relaxed) != free {
        DATA.set_pull(if free { Pull::Up } else { Pull::Down });
    }
}

/// From now on, the device is there. The bus must have set up its pins.
fn watch() {
    DATA.watch(Some(Edge::Both));
    CLOCK.watch(Some(Edge::Both));
}

/// Eight bytes go to the pretended device and come back, each time to another place. Nobody has the next
/// address, and the bus has to say so.
pub fn load(cx: &ThreadCx, load: &Load, device: I2cDevice) -> ! {
    // The first transfer sets up the pins.
    let _ = device.bus.in_thread(cx).write(device.address, &[0]);
    watch();
    let mut seed = 0u8;
    load.work(cx, || {
        seed = seed.wrapping_add(1);
        let (mut sent, mut got) = ([0; 9], [0; 8]);
        fill(&mut sent, seed);
        sent[0] = seed % 8 * 8;
        let mut bus = device.bus.in_thread(cx);
        let written = bus.write(device.address, &sent);
        let read = bus.write_read(device.address, &sent[..1], &mut got);
        let nobody = bus.write(device.address + 1, &[0]);
        let right = written.is_ok()
            && read.is_ok()
            && got == sent[1..]
            && nobody.is_err_and(|e| e.kind() == ErrorKind::NoAcknowledge(Address));
        if !right {
            println!("I2C: {written:?} {read:?} {nobody:?}, sent {sent:02x?}, got {got:02x?}");
        }
        right.into()
    })
}
