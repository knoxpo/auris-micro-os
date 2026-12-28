//! A Bluetooth LE device that offers values to phones, with the feature `bluetooth`. It needs no other
//! package, and nothing in the build script. A program without the feature holds none of this code.
//!
//! The structs say what the device offers, and [`Device`] and [`Phone`] say what happens:
//!
//! ```ignore
//! use auris::{
//!     ThreadCx,
//!     bluetooth::{self, Bluetooth, Device, Event},
//! };
//!
//! #[bluetooth::device(name = "Auris lamp")]
//! struct Lamp {
//!     light: Light,
//! }
//!
//! #[bluetooth::service(uuid = "6b2f0010-7f0a-4c39-9d3c-1f6a3d1c5e20")]
//! struct Light {
//!     #[value(uuid = "6b2f0011-7f0a-4c39-9d3c-1f6a3d1c5e20", read, write)]
//!     on: bool,
//! }
//!
//! #[auris::main(priority = 10, stack = 24576)]
//! fn main(cx: ThreadCx) -> ! {
//!     // This blocks, so it cannot be in an async task.
//!     let bluetooth = bluetooth::start(&cx).expect("the radio starts");
//!     auris::run_tasks(&cx, |spawner| spawner.spawn(lamp(bluetooth).unwrap()))
//! }
//!
//! #[auris::task]
//! async fn lamp(bluetooth: Bluetooth) {
//!     let ended = Lamp::run(bluetooth, serve).await;
//!     panic!("Bluetooth has stopped: {ended:?}");
//! }
//!
//! async fn serve(lamp: &Device<'_, Lamp>) -> bluetooth::Error {
//!     loop {
//!         let phone = match lamp.advertise().await {
//!             Ok(phone) => phone,
//!             Err(error) => return error,
//!         };
//!         loop {
//!             match phone.next().await {
//!                 Event::Write(write) => {
//!                     if let Some(on) = write.get(&lamp.light.on) {
//!                         auris::println!("light {on}");
//!                     }
//!                     write.accept().await;
//!                 }
//!                 Event::Disconnected(_) => break,
//!                 _ => {}
//!             }
//!         }
//!     }
//! }
//! ```
//!
//! **Who may connect.** Everyone near can connect, and use each value that is not `paired`. For one that
//! is, the connection has to be encrypted, so the phone has to pair first. Nobody can pair until the
//! program calls [`Device::allow_pairing_until`].
//!
//! **Pairing does not prove who the phone is.** Do not let it alone decide about anything that matters.
//! The device always uses the same address, so others can recognise it.
//!
//! **Coming back.** Without the setting `remember`, a phone pairs again on each connection. With it, the
//! program can keep the [`Key`] of up to [`PHONES`] phones, and such a phone comes back without pairing. Only
//! while another phone pairs, it is disconnected and has to try again:
//!
//! 1. After [`Event::Paired`], [`Phone::key`] gives the key. The program stores [`Key::to_bytes`], as one
//!    record and in another thread, because flash is slow.
//! 2. When that is done, and at each start, it reads all keys back and gives them to [`Device::know`].
//! 3. [`Event::Known`] says which of them has come back.
//!
//! **That it is the same phone as before does not say that it is allowed anything.** The keys are secret, and
//! who has them can come in as that phone.
//!
//! Everything here runs in one thread, with 24 KiB of stack. Pairing needs the most, about 12 KiB. What `run`
//! returns is a future of about 7.5 KiB, and the compiler can decide to copy it on the stack. A small device
//! with one connection has room for one copy. One with more connections or many values, or a build without
//! link-time optimisation (`lto`), needs a larger stack for that. Await the future where you make it, or use
//! `pin!` on it, and give large values to the task by reference. What `main` holds while the tasks run takes
//! from the same stack. The radio needs 48 KiB in the upper data RAM, and the memory below the main data RAM,
//! which is of no other use.

#[doc(hidden)]
pub use auris_bluetooth_device as __private;
pub use auris_bluetooth_device::{
    AsGatt, Error, Event, FromGatt, FromGattError, Key, Link, NoKey, PHONES, Phone, Reason, Timing,
    Value, Write,
};
/// Makes a struct of services a device, and gives it the function `run`. Its settings:
///
/// - `name`, which phones show. It has 1 to 29 bytes.
/// - `connections`, how many phones can be connected at once. It is 1 if it is not there. Each more takes
///   memory, and a task of its own that calls [`Device::advertise`].
/// - `remember`, without a value, if the program keeps the keys of phones. See [`Device::know`].
///
/// `Lamp::run(bluetooth, work)` takes what `start` gives, and runs the async function `work` with the
/// [`Device`]. It ends when `work` returns, or with an error when the radio fails.
///
/// The device advertises the UUID of its first service, and tells its name to those who ask.
pub use auris_macros::bluetooth_device as device;
/// Makes a struct of values a service. Its only setting is `uuid`, a text such as
/// `"6b2f0010-7f0a-4c39-9d3c-1f6a3d1c5e20"`, or a short number such as `0x180F` for a service from the
/// Bluetooth standard. Make a random one for your own service, and count up from it for the values.
///
/// Each field needs `#[value(...)]`, and becomes a [`Value`] of its type. The settings:
///
/// - `uuid`, as above.
/// - `read`, `write`, `write_without_response` and `notify` are what a phone may do. At least one has to
///   be there. After `write`, the phone gets an answer.
///   At most 9 values of a device can have `notify`.
/// - `paired`: only a phone that has paired may do so. That can be up to 31 seconds before
///   [`Event::Paired`].
/// - `initial`, the first value. Without it, that is the default of the type.
///
/// The type is a number, `bool`, `[u8; N]`, or a `Vec<u8, N>` or `String<N>` of the package `heapless`.
/// Others can implement [`AsGatt`] and [`FromGatt`]. A value has at most 512 bytes, but a phone can only
/// write as many at once as fit into one packet, at most 244.
pub use auris_macros::bluetooth_service as service;

#[cfg(all(feature = "esp32", target_arch = "xtensa"))]
mod chip {
    use auris_kernel::ThreadCx;
    use auris_start_esp32::bluetooth::Radio;
    pub use auris_start_esp32::bluetooth::{HeapUse, StartError, heap_use, longest_pause};

    /// The radio, ready for a device. `run`, which the decorator adds to the device, takes it.
    pub type Bluetooth<L = Radio> = auris_bluetooth_device::Bluetooth<L>;
    /// The running device. It also has the services, by the names of their fields.
    pub type Device<'a, S, L = Radio> = auris_bluetooth_device::Device<'a, S, L>;

    /// Starts the radio, once. It blocks, so it belongs in a plain main or thread, before the tasks run.
    /// The radio cannot be switched off again.
    pub fn start(cx: &ThreadCx) -> Result<Bluetooth, StartError> {
        auris_start_esp32::bluetooth::start(cx).map(Bluetooth::new)
    }
}
#[cfg(not(all(feature = "esp32", target_arch = "xtensa")))]
pub use auris_bluetooth_device::{Bluetooth, Device};
#[cfg(all(feature = "esp32", target_arch = "xtensa"))]
pub use chip::*;
