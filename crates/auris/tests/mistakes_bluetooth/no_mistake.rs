#![crate_type = "lib"]
#![deny(warnings)]
#![forbid(unsafe_code)]

use auris::bluetooth::{self, Bluetooth, Device, Error, Event, Link};

/// A comment stays.
#[bluetooth::device(name = "Lamp", connections = LAMPS)]
pub struct Lamp {
    light: Light,
    r#type: Light,
}

const LAMPS: usize = 1;

/// Not public, and nobody has to use the values.
#[bluetooth::service(uuid = "6b2f0000-7f0a-4c39-9d3c-1f6a3d1c5e20")]
struct Light {
    #[value(uuid = "6B2F0001-7F0A-4C39-9D3C-1F6A3D1C5E20", read, write, notify, paired, initial = LAMPS as u8)]
    r#in: u8,
    #[value(uuid = 0x2A19, write_without_response)]
    /// Bytes.
    others: [u8; 4],
}

pub async fn lamp<L: Link>(bluetooth: Bluetooth<L>) -> Result<Error, Error> {
    Lamp::run(bluetooth, serve).await
}

async fn serve<L: Link>(lamp: &Device<'_, Lamp, L>) -> Error {
    loop {
        let phone = match lamp.advertise().await {
            Ok(phone) => phone,
            Err(error) => return error,
        };
        loop {
            match phone.next().await {
                Event::Write(write) if write.get(&lamp.light.r#in).is_some() => write.accept().await,
                Event::Write(write) => write.refuse().await,
                Event::Disconnected(_) => break,
                _ => {}
            }
        }
    }
}
