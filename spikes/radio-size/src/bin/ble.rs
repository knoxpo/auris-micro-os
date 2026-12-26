//! Espressif's `examples/ble/bas_peripheral` (esp-hal tag `esp-radio-v1.0.0-rc.0`), cut down to
//! the ESP32 and moved from trouble-host 0.8.0 to 0.7.0.
//!
//! `pairing` and `bond-store` add the parts for pairing from TrouBLE's own
//! `ble_bas_peripheral_bonding` example, at the commit that trouble-host 0.7.0 came from.
#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_futures::{join::join, select::select};
use embassy_time::Timer;
use esp_alloc as _;
use esp_backtrace as _;
use esp_hal::{
    clock::{ClockConfig, CpuClock, ll::BleLpClkConfig},
    timer::timg::TimerGroup,
};
use esp_radio::ble::controller::BleConnector;
use log::{info, warn};
use trouble_host::prelude::*;

esp_bootloader_esp_idf::esp_app_desc!();

const CONNECTIONS_MAX: usize = 1;
const L2CAP_CHANNELS_MAX: usize = 2; // Signal + att

#[esp_hal::main]
async fn main(_s: Spawner) {
    let mut clocks = ClockConfig::from(CpuClock::max());
    clocks.ble_lp_clk = Some(BleLpClkConfig::Xtal);
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(clocks));
    esp_log::init_uart!(peripherals);
    esp_alloc::heap_allocator!(size: 72 * 1024);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    #[cfg(feature = "light-sleep")]
    {
        let sleep = esp_rtos::sleep::configure(peripherals.LPWR);
        esp_rtos::start_with_idle_hook(timg0.timer0, sleep.light_sleep_hook);
    }
    #[cfg(not(feature = "light-sleep"))]
    esp_rtos::start(timg0.timer0);

    report("before the radio");
    let connector = BleConnector::new(
        peripherals.BT,
        esp_radio::ble::Config::default().with_modem_sleep(true),
    )
    .unwrap();
    report("radio started");
    let controller: ExternalController<_, 1> = ExternalController::new(connector);

    #[cfg(feature = "bond-store")]
    let bonds = store::Bonds::new(peripherals.FLASH);
    #[cfg(not(feature = "bond-store"))]
    let bonds = ();
    run(controller, bonds).await;
}

/// Shows heap use, in builds that are not measured.
fn report(_when: &str) {
    #[cfg(feature = "report")]
    {
        let s = esp_alloc::HEAP.stats();
        info!(
            "[heap] {}: size {}, used {}, peak {}, free {}",
            _when,
            s.size,
            s.current_usage,
            s.max_usage,
            s.size - s.current_usage
        );
    }
}

#[cfg(feature = "bond-store")]
use store::Bonds;
#[cfg(not(feature = "bond-store"))]
type Bonds = ();

/// The bond in flash, as TrouBLE's bonding example stores it: in the last two sectors.
#[cfg(feature = "bond-store")]
mod store {
    use embassy_embedded_hal::adapter::BlockingAsync;
    use embedded_storage::nor_flash::NorFlash;
    use esp_storage::FlashStorage;
    use sequential_storage::cache::NoCache;
    use sequential_storage::map::{MapConfig, MapStorage, PostcardValue};
    use serde::{Deserialize, Serialize};
    use trouble_host::prelude::*;

    #[derive(Serialize, Deserialize)]
    struct Stored(BondInformation);
    impl<'a> PostcardValue<'a> for Stored {}

    pub struct Bonds {
        map: MapStorage<(), BlockingAsync<FlashStorage<'static>>, NoCache>,
        buffer: [u8; 64],
    }

    impl Bonds {
        pub fn new(flash: esp_hal::peripherals::FLASH<'static>) -> Self {
            let flash = FlashStorage::new(flash);
            let end = flash.capacity() as u32;
            let start = end - 2 * <FlashStorage as NorFlash>::ERASE_SIZE as u32;
            let map = MapStorage::new(
                BlockingAsync::new(flash),
                MapConfig::new(start..end),
                NoCache::new(),
            );
            Self {
                map,
                buffer: [0; 64],
            }
        }

        pub async fn load(&mut self) -> Option<BondInformation> {
            let stored: Option<Stored> = self.map.fetch_item(&mut self.buffer, &()).await.unwrap();
            stored.map(|s| s.0)
        }

        pub async fn save(&mut self, bond: BondInformation) {
            self.map
                .store_item(&mut self.buffer, &(), &Stored(bond))
                .await
                .unwrap();
        }
    }
}

#[gatt_server]
struct Server {
    battery_service: BatteryService,
}

#[cfg(not(feature = "pairing"))]
#[gatt_service(uuid = service::BATTERY)]
struct BatteryService {
    #[descriptor(uuid = descriptors::VALID_RANGE, read, value = [0, 100])]
    #[descriptor(uuid = descriptors::MEASUREMENT_DESCRIPTION, name = "hello", read, value = "Battery Level", type = &'static str)]
    #[characteristic(uuid = characteristic::BATTERY_LEVEL, read, notify, value = 10)]
    level: u8,
    #[characteristic(uuid = "408813df-5dd4-1f87-ec11-cdb001100000", write, read, notify)]
    status: bool,
}

/// With pairing, a phone can read the level only over an encrypted link. This makes it pair.
#[cfg(feature = "pairing")]
#[gatt_service(uuid = service::BATTERY)]
struct BatteryService {
    #[descriptor(uuid = descriptors::VALID_RANGE, read, value = [0, 100])]
    #[descriptor(uuid = descriptors::MEASUREMENT_DESCRIPTION, name = "hello", read, value = "Battery Level", type = &'static str)]
    #[characteristic(uuid = characteristic::BATTERY_LEVEL, read, notify, value = 10, permissions(encrypted))]
    level: u8,
    #[characteristic(uuid = "408813df-5dd4-1f87-ec11-cdb001100000", write, read, notify)]
    status: bool,
}

async fn run<C: Controller>(controller: C, bonds: Bonds) {
    // Fixed, as in both examples. A product would use its own address.
    let address: Address = Address::random([0xff, 0x8f, 0x1a, 0x05, 0xe4, 0xff]);
    info!("Our address = {:?}", address);

    let mut resources: HostResources<_, DefaultPacketPool, CONNECTIONS_MAX, L2CAP_CHANNELS_MAX> =
        HostResources::new();
    let stack = trouble_host::new(controller, &mut resources)
        .set_random_address(address)
        .build();

    #[cfg_attr(not(feature = "bond-store"), allow(unused_mut, clippy::let_unit_value))]
    let mut bonds = bonds;
    #[cfg(feature = "bond-store")]
    match bonds.load().await {
        Some(bond) => {
            info!("Bond stored. Adding to stack.");
            stack.add_bond_information(bond).unwrap();
        }
        None => info!("No bond stored."),
    }

    let runner = stack.runner();
    let mut peripheral = stack.peripheral();

    info!("Starting advertising and GATT service");
    let server = Server::new_with_config(GapConfig::Peripheral(PeripheralConfig {
        name: "TrouBLE",
        appearance: &appearance::power_device::GENERIC_POWER_DEVICE,
    }))
    .unwrap();

    let _ = join(ble_task(runner), async {
        loop {
            match advertise("Trouble Example", &mut peripheral, &server).await {
                Ok(conn) => {
                    #[cfg(feature = "pairing")]
                    conn.raw().set_bondable(true).unwrap();
                    let a = gatt_events_task(&server, &conn, &mut bonds);
                    let b = custom_task(&server, &conn, &stack);
                    select(a, b).await;
                    report("connection closed");
                }
                Err(e) => panic!("[adv] error: {:?}", e),
            }
        }
    })
    .await;
}

async fn ble_task<C: Controller, P: PacketPool>(mut runner: Runner<'_, C, P>) {
    loop {
        if let Err(e) = runner.run().await {
            panic!("[ble_task] error: {:?}", e);
        }
    }
}

async fn gatt_events_task<P: PacketPool>(
    server: &Server<'_>,
    conn: &GattConnection<'_, '_, P>,
    _bonds: &mut Bonds,
) -> Result<(), Error> {
    let level = server.battery_service.level;
    let reason = loop {
        match conn.next().await {
            GattConnectionEvent::Disconnected { reason } => break reason,
            #[cfg(feature = "pairing")]
            GattConnectionEvent::PairingComplete {
                security_level,
                bond,
            } => {
                info!("[gatt] pairing complete: {:?}", security_level);
                // The stack itself keeps the bond in RAM.
                if let Some(_bond) = bond {
                    #[cfg(feature = "bond-store")]
                    _bonds.save(_bond).await;
                    info!("[gatt] bonded");
                }
                report("paired");
            }
            #[cfg(feature = "pairing")]
            GattConnectionEvent::PairingFailed(err) => {
                log::error!("[gatt] pairing error: {:?}", err);
            }
            GattConnectionEvent::Gatt { event } => {
                match &event {
                    GattEvent::Read(event) => {
                        if event.handle() == level.handle {
                            let value = conn.get(&level);
                            info!("[gatt] Read Event to Level Characteristic: {:?}", value);
                        }
                    }
                    GattEvent::Write(event) => {
                        event.with_data(|offset, data| {
                            info!(
                                "[gatt] Write Event to Level Characteristic at {}: {:?}",
                                offset, data
                            )
                        });
                    }
                    #[cfg(feature = "pairing")]
                    GattEvent::NotAllowed(event) => {
                        info!("[gatt] not allowed, handle {:?}", event.handle());
                    }
                    _ => {}
                };
                match event.accept() {
                    Ok(reply) => reply.send().await,
                    Err(e) => warn!("[gatt] error sending response: {:?}", e),
                };
            }
            _ => {}
        }
    };
    info!("[gatt] disconnected: {:?}", reason);
    Ok(())
}

async fn advertise<'values, 'server, C: Controller>(
    name: &'values str,
    peripheral: &mut Peripheral<'values, C, DefaultPacketPool>,
    server: &'server Server<'values>,
) -> Result<GattConnection<'values, 'server, DefaultPacketPool>, BleHostError<C::Error>> {
    let mut advertiser_data = [0; 31];
    let len = AdStructure::encode_slice(
        &[
            AdStructure::Flags(LE_GENERAL_DISCOVERABLE | BR_EDR_NOT_SUPPORTED),
            AdStructure::IncompleteServiceUuids16(&[[0x0f, 0x18]]),
            AdStructure::CompleteLocalName(name.as_bytes()),
        ],
        &mut advertiser_data[..],
    )?;
    let advertiser = peripheral
        .advertise(
            &Default::default(),
            Advertisement::ConnectableScannableUndirected {
                adv_data: &advertiser_data[..len],
                scan_data: &[],
            },
        )
        .await?;
    // Printed only after the controller has accepted the command to advertise.
    info!("[adv] advertising");
    report("advertising");
    let conn = advertiser.accept().await?.with_attribute_server(server)?;
    info!("[adv] connection established");
    Ok(conn)
}

async fn custom_task<C: Controller, P: PacketPool>(
    server: &Server<'_>,
    conn: &GattConnection<'_, '_, P>,
    stack: &Stack<'_, C, P>,
) {
    let mut tick: u8 = 0;
    let level = server.battery_service.level;
    loop {
        tick = tick.wrapping_add(1);
        info!("[custom_task] notifying connection of tick {}", tick);
        if level.notify(conn, &tick, true).await.is_err() {
            info!("[custom_task] error notifying connection");
            break;
        };
        if let Ok(rssi) = conn.raw().rssi(stack).await {
            info!("[custom_task] RSSI: {:?}", rssi);
        } else {
            info!("[custom_task] error getting RSSI");
            break;
        };
        Timer::after_secs(2).await;
    }
}
