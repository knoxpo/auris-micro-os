//! The radio for a Bluetooth host in async tasks.

use core::{
    mem,
    task::{Context, Poll, ready},
};
use esp_wifi_sys_esp32::include::CONFIG_BTDM_CTRL_BLE_MAX_CONN_EFF;

use auris_bluetooth::{Link, Refused};
use auris_chip_esp32::random;
use embassy_sync::waitqueue::MultiWakerRegistration;

use crate::{
    controller::Radio,
    packet::{self, Packet},
    services::Masked,
};

/// The async tasks that wait for something. With more than 4, some look more often than they need.
pub struct Wake(Masked<MultiWakerRegistration<4>>);

impl Wake {
    pub const fn new() -> Self {
        Self(Masked::new(MultiWakerRegistration::new()))
    }

    /// A task does this before it looks, so that it misses nothing.
    pub fn register(&self, cx: &Context) {
        self.0.with(|tasks| tasks.register(cx.waker()));
    }

    /// From a thread or a handler.
    pub fn wake(&self) {
        // The tasks are woken outside, to mask interrupts only for a short time.
        let mut tasks = self
            .0
            .with(|tasks| mem::replace(tasks, MultiWakerRegistration::new()));
        tasks.wake();
    }
}

impl Link for Radio {
    const CONNECTIONS: usize = CONFIG_BTDM_CTRL_BLE_MAX_CONN_EFF as usize;
    type Packet = Packet;

    fn poll_receive(&self, cx: &mut Context) -> Poll<Packet> {
        packet::ARRIVED.register(cx);
        if packet::WAITING.try_acquire() {
            Poll::Ready(packet::take())
        } else {
            Poll::Pending
        }
    }

    fn poll_send(&self, cx: &mut Context, packet: &[u8]) -> Poll<Result<(), Refused>> {
        Poll::Ready(ready!(self.poll_send(cx, packet)).map_err(|_| Refused))
    }

    /// The radio is the noise source, and it runs as long as a [`Radio`] exists.
    fn fill_random(&self, bytes: &mut [u8]) -> Result<(), Refused> {
        random::fill(bytes).map_err(|_| Refused)
    }
}
