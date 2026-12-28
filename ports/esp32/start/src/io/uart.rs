//! The chip side of UART1 and UART2 for `auris::wiring`.

pub use auris_chip_esp32::uart::{Lost, Parity};
use auris_chip_esp32::{
    pin::Pin,
    uart::{Config, Port},
};
pub use auris_kernel_esp32::uart::{ThreadUart, Uart, UartError};

/// `number` is that of the chip's UART.
///
/// # Panics
/// If there is no such UART for programs, or somebody has it already, or as [`Uart::new`] and
/// [`Config::new`] do.
pub fn uart(
    number: u8,
    tx: Option<Pin>,
    rx: Option<Pin>,
    baud: u32,
    parity: Parity,
    stop_bits: u8,
) -> Uart {
    let port = match number {
        1 => Port::One,
        2 => Port::Two,
        _ => panic!("the chip has no such UART"),
    };
    let uart = Uart::new(port, tx, rx, Config::new(baud, parity, stop_bits));
    uart.expect("only the board module makes this UART")
}
