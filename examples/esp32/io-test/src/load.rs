//! One thread for each kind of peripheral. It works in rounds while the test wants it to, and counts
//! the rounds and what went wrong.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use auris::{
    Deadline, Duration, ThreadCx,
    embedded_hal::{
        i2c::{Error as _, ErrorKind, I2c as _, NoAcknowledgeSource::Address},
        pwm::SetDutyCycle,
        spi::SpiDevice as _,
    },
    wiring::{
        I2cDevice, OneWire, OneWireError, OneWireTrait, PulseInput, PwmOutput, SpiDevice, SpiError,
        Uart, Wave,
    },
};
use auris_chip_esp32::{
    pin::Pin,
    spi,
    uart::{self, Port},
};

pub struct Load {
    pub name: &'static str,
    wanted: AtomicBool,
    busy: AtomicBool,
    pub rounds: AtomicU32,
    pub wrong: AtomicU32,
    /// How often a controller did not answer in time. Not in `wrong`.
    pub stuck: AtomicU32,
}

enum Round {
    Right,
    Wrong,
    Stuck,
}

impl From<bool> for Round {
    fn from(right: bool) -> Self {
        if right { Self::Right } else { Self::Wrong }
    }
}

impl Load {
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            wanted: AtomicBool::new(false),
            busy: AtomicBool::new(false),
            rounds: AtomicU32::new(0),
            wrong: AtomicU32::new(0),
            stuck: AtomicU32::new(0),
        }
    }

    /// Starts to count from zero.
    pub fn start(&self) {
        for count in [&self.rounds, &self.wrong, &self.stuck] {
            count.store(0, Relaxed);
        }
        self.wanted.store(true, Relaxed);
    }

    pub fn stop(&self) {
        self.wanted.store(false, Relaxed);
    }

    /// Whether a round still runs after [`stop`](Self::stop).
    pub fn is_busy(&self) -> bool {
        self.busy.load(Relaxed)
    }

    fn work(&self, cx: &ThreadCx, mut round: impl FnMut() -> Round) -> ! {
        loop {
            self.busy.store(true, Relaxed);
            if !self.wanted.load(Relaxed) {
                self.busy.store(false, Relaxed);
                cx.sleep(Duration::from_millis(2));
                continue;
            }
            match round() {
                Round::Right => {}
                Round::Wrong => drop(self.wrong.fetch_add(1, Relaxed)),
                Round::Stuck => drop(self.stuck.fetch_add(1, Relaxed)),
            }
            self.rounds.fetch_add(1, Relaxed);
        }
    }
}

fn within(cx: &ThreadCx, ms: u64) -> Deadline {
    Deadline::at(cx.now() + Duration::from_millis(ms))
}

fn fill(bytes: &mut [u8], seed: u8) {
    for (n, byte) in bytes.iter_mut().enumerate() {
        *byte = (n as u8).wrapping_mul(37).wrapping_add(seed);
    }
}

/// The thread with the serial lines gives up UART1, and UART2 hears itself from then on.
pub static WITHOUT_ONE: AtomicBool = AtomicBool::new(false);

/// `outputs` are the pins on which the two send.
pub fn uarts(cx: &ThreadCx, load: &Load, one: Uart, mut two: Uart, outputs: [Pin; 2]) -> ! {
    uart::hear(Port::One, outputs[1]);
    uart::hear(Port::Two, outputs[0]);
    let mut one = Some(one);
    let mut seed = 0u8;
    // What came before the ports heard each other.
    empty(cx, &mut two);
    one.as_mut().map(|one| empty(cx, one));
    load.work(cx, || {
        if one.is_some() && WITHOUT_ONE.load(Relaxed) {
            one = None;
            uart::hear(Port::Two, outputs[1]);
            empty(cx, &mut two);
        }
        seed = seed.wrapping_add(1);
        let mut sent = [0; 100];
        fill(&mut sent, seed);
        // More than the board file gives time for: 100 bytes take 10 ms.
        let end = within(cx, 100);
        let mut right = two.write(cx, &sent, end).is_ok();
        match &mut one {
            Some(one) => {
                right &= one.write(cx, &sent, end).is_ok();
                right &= receives(cx, one, &sent, end) & receives(cx, &mut two, &sent, end);
            }
            None => right &= receives(cx, &mut two, &sent, end),
        }
        if !right {
            empty(cx, &mut two);
            one.as_mut().map(|one| empty(cx, one));
        }
        right.into()
    })
}

fn receives(cx: &ThreadCx, uart: &mut Uart, sent: &[u8; 100], end: Deadline) -> bool {
    let (mut got, mut count) = ([0; 100], 0);
    while count < got.len() {
        match uart.read(cx, &mut got[count..], end) {
            Ok(more) => count += more,
            Err(_) => return false,
        }
    }
    got == *sent
}

/// Reads until nothing has come for 20 ms, but for a second at most.
fn empty(cx: &ThreadCx, uart: &mut Uart) {
    let end = within(cx, 1000);
    while uart.read(cx, &mut [0; 64], within(cx, 20)) != Err(auris::wiring::UartError::TimedOut)
        && Deadline::at(cx.now()) < end
    {}
}

/// `mosi` is the pin on which the bus sends.
pub fn spi(cx: &ThreadCx, load: &Load, mut device: SpiDevice, bus: spi::Bus, mosi: Pin) -> ! {
    // The first transfer sets up the pins.
    let _ = device.in_thread(cx).write(&[0]);
    spi::hear(bus, mosi);
    let mut seed = 0u8;
    load.work(cx, || {
        seed = seed.wrapping_add(1);
        let (mut sent, mut got) = ([0; 300], [0; 300]);
        fill(&mut sent, seed);
        match device.in_thread(cx).transfer(&mut got, &sent) {
            Ok(()) => (got == sent).into(),
            Err(SpiError::Stuck) => Round::Stuck,
        }
    })
}

/// Whether both levels are right, to 0.3 % of the period and a step of the input.
fn is_near(wave: Wave, period_ns: u32, high_thousandths: u32) -> bool {
    let high = period_ns / 1000 * high_thousandths;
    let most = period_ns * 3 / 1000 + 80;
    wave.high_ns.abs_diff(high) <= most && wave.low_ns.abs_diff(period_ns - high) <= most
}

pub fn waves(
    cx: &ThreadCx,
    load: &Load,
    mut fan: PwmOutput,
    mut backlight: PwmOutput,
    mut fan_signal: PulseInput,
    mut light_signal: PulseInput,
) -> ! {
    let mut round = 0;
    load.work(cx, || {
        round += 1;
        let part = [200, 350, 500, 800][round % 4];
        for output in [&mut fan, &mut backlight] {
            let duty = u32::from(output.max_duty_cycle()) * part / 1000;
            let Ok(()) = output.set_duty_cycle(duty as u16);
        }
        // The old duty has to be gone.
        cx.sleep(Duration::from_millis(3));
        let fan = fan_signal.measure(cx, within(cx, 500));
        let light = light_signal.measure(cx, within(cx, 500));
        // On is low for the backlight.
        let right = fan.is_ok_and(|wave| is_near(wave, 40_000, part))
            && light.is_ok_and(|wave| is_near(wave, 1_000_000, 1000 - part));
        right.into()
    })
}

/// There is no device, so each bit comes back as it was sent.
pub fn one_wire(cx: &ThreadCx, load: &Load, bus: OneWire) -> ! {
    let mut byte = 0u8;
    load.work(cx, || {
        byte = byte.wrapping_add(37);
        let mut bus = bus.in_thread(cx);
        let mut right = bus.reset() == Err(OneWireError::NoDevice);
        right &= bus.exchange(byte, 8) == Ok(byte);
        // Few bits too, so that each of the two buses often begins when the other one ends.
        for count in 1..=8 {
            let bits = byte & (0xFF >> (8 - count));
            right &= bus.exchange(bits, count) == Ok(bits);
        }
        right.into()
    })
}

/// There is no device here either, and the bus has to say so.
pub fn i2c(cx: &ThreadCx, load: &Load, device: I2cDevice) -> ! {
    load.work(cx, || {
        let result = device.bus.in_thread(cx).write(device.address, &[0]);
        let right = result.is_err_and(|e| e.kind() == ErrorKind::NoAcknowledge(Address));
        // It fails after the address, so without this it would only do that.
        cx.sleep(Duration::from_millis(1));
        right.into()
    })
}
