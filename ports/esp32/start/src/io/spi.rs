//! The chip side of SPI2 and SPI3 for `auris::wiring`.

pub use auris_chip_esp32::spi::Error as SpiError;
use auris_chip_esp32::{pin::Pin, spi::Bus};
pub use auris_kernel_esp32::spi::{SpiBus, SpiDevice, ThreadSpi};

/// `number` is that of the chip's SPI controller.
///
/// # Panics
/// If programs cannot have this controller, or as [`SpiBus::new`] does.
pub const fn spi_bus(number: u8, sck: Pin, mosi: Option<Pin>, miso: Option<Pin>) -> SpiBus {
    let bus = match number {
        2 => Bus::Two,
        3 => Bus::Three,
        _ => panic!("programs cannot have this bus"),
    };
    SpiBus::new(bus, sck, mosi, miso)
}

/// Swapped lines would look like a missing device, so the compiler checks them.
const _: () = {
    use auris_chip_esp32::wiring::pin;
    let bus = spi_bus(2, pin(18), Some(pin(23)), Some(pin(19)));
    let (clock, Some(mosi), Some(miso)) = bus.__lines() else {
        panic!("a line is missing");
    };
    assert!(clock.number() == 18 && mosi.number() == 23 && miso.number() == 19);
};
