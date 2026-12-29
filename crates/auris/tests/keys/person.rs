//! A phone with the real Bluetooth host, and with what it keeps while its power is off.

use std::cell::{Cell, RefCell};

use auris::{
    embassy_futures::select::{Either, select},
    embassy_time::{Duration, Instant, Timer, with_timeout},
};
use auris_bluetooth::Hci;
use trouble_host::{
    connection::{ConnectConfig, Connection, ConnectionEvent, ScanConfig},
    prelude::*,
};

use super::air::{Address as OnAir, Air, Controller, DEVICE};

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
        (true, crate::aes::changing_address(key, self.times.get()))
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
}
