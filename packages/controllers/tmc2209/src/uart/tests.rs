extern crate std;
use super::*;
use std::collections::VecDeque;
use std::vec::Vec;

#[derive(Default)]
struct Port {
    reply: VecDeque<u8>,
    pending: Vec<u8>,
    writes: Vec<(u8, u32)>,
    echo: bool,
    no_ack: bool,
    timeout: bool,
    corrupt: bool,
    address: u8,
    counter: u8,
}
impl embedded_io::ErrorType for Port {
    type Error = ErrorKind;
}
impl Read for Port {
    fn read(&mut self, bytes: &mut [u8]) -> core::result::Result<usize, ErrorKind> {
        if self.timeout {
            return Err(ErrorKind::TimedOut);
        }
        match self.reply.pop_front() {
            Some(b) => {
                bytes[0] = b;
                Ok(1)
            }
            None => Ok(0),
        }
    }
}
impl Write for Port {
    fn write(&mut self, frame: &[u8]) -> core::result::Result<usize, ErrorKind> {
        let n = frame.len().min(2);
        self.pending.extend_from_slice(&frame[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> core::result::Result<(), ErrorKind> {
        let buffer = core::mem::take(&mut self.pending);
        assert_eq!(buffer[..2], [5, self.address]);
        assert_eq!(crc(&buffer[..buffer.len() - 1]), *buffer.last().unwrap());
        if self.echo {
            self.reply.extend(buffer.iter().copied());
        }
        let reg = buffer[2];
        if reg & 128 == 0 {
            assert_eq!(buffer.len(), 4);
            let data: u32 = match reg {
                IOIN => 0x2100_0000,
                GCONF => 1,
                CHOPCONF => 0x1000_0053,
                IFCNT => u32::from(self.counter),
                SG_RESULT => 18,
                DRV_STATUS => 0x4014_0021,
                _ => panic!("unexpected register"),
            };
            let [a, b, c, d] = data.to_be_bytes();
            let mut response = [5, 255, reg, a, b, c, d, 0];
            response[7] = crc(&response[..7]) ^ u8::from(self.corrupt);
            self.reply.extend(response);
        } else {
            assert_eq!(buffer.len(), 8);
            let word = u32::from_be_bytes(buffer[3..7].try_into().unwrap());
            self.writes.push((reg & 127, word));
            if !self.no_ack {
                self.counter = self.counter.wrapping_add(1);
            }
        }
        Ok(())
    }
}
struct Delay;
impl DelayNs for Delay {
    fn delay_ns(&mut self, ns: u32) {
        assert!(ns >= 104_000);
    }
}
const CURRENT: Current = Current {
    hold: 4,
    run: 20,
    delay: 2,
};

#[test]
fn read_gconf_and_ifcnt_match_known_crc_values() {
    assert_eq!(crc(&[5, 0, 0]), 0x48);
    assert_eq!(crc(&[5, 0, 2]), 0x8f);
}

#[test]
fn verified_register_configuration_with_fragmented_frames() {
    for echo in [true, false] {
        let port = Port {
            echo,
            address: 3,
            counter: 255,
            ..Default::default()
        };
        let mut uart = Uart::new(port, 3, 115200, echo, Delay).unwrap();
        uart.configure(16, CURRENT).unwrap();
        uart.stall_guard(9, 500).unwrap();
        let d = uart.diagnostics().unwrap();
        assert!(d.thermal_warning() && d.short_circuit());
        assert_eq!(d.current_scale(), 20);
        assert!(!d.open_load() && !d.standstill() && !d.shutdown());
        assert!(!d.stall_below(8) && d.stall_below(9));
        let port = uart.release();
        assert_eq!(port.counter, 4);
        assert_eq!(
            port.writes,
            [
                (0x10, 0x21404),
                (0x6c, 0x1400_0053),
                (0, 0xc1),
                (0x40, 9),
                (0x14, 500)
            ]
        );
        assert!(port.reply.is_empty());
    }
}

#[test]
fn corrupt_frame_bad_echo_timeout_and_lost_write_are_errors() {
    for (port, echo, reason) in [
        (
            Port {
                corrupt: true,
                ..Default::default()
            },
            false,
            Error::Protocol,
        ),
        (Port::default(), true, Error::Protocol),
        (
            Port {
                timeout: true,
                ..Default::default()
            },
            false,
            Error::Timeout,
        ),
        (
            Port {
                no_ack: true,
                ..Default::default()
            },
            false,
            Error::Protocol,
        ),
    ] {
        let mut uart = Uart::new(port, 0, 115200, echo, Delay).unwrap();
        assert_eq!(uart.configure(16, CURRENT), Err(reason));
        assert!(uart.release().writes.len() <= 1);
    }
}

#[test]
fn rejects_invalid_configuration_before_making_a_write() {
    let mut uart = Uart::new(Port::default(), 0, 115200, false, Delay).unwrap();
    for invalid in [0, 3, 512] {
        assert_eq!(uart.configure(invalid, CURRENT), Err(Error::InvalidValue));
    }
    assert_eq!(
        uart.configure(8, Current { run: 32, ..CURRENT }),
        Err(Error::InvalidValue)
    );
    assert_eq!(uart.stall_guard(1, 1 << 20), Err(Error::InvalidValue));
    assert!(uart.release().writes.is_empty());
}
